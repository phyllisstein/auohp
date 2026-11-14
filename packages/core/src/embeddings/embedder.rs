//! On-device sentence embeddings: Qwen3-Embedding-0.6B through `ort`.
//!
//! `scripts/download-models.py` exports the sentence-transformers pipeline to
//! ONNX whole, so the graph tokenizes nothing but does everything after:
//! transformer, last-token pooling, and L2 normalization. This module's job
//! is the two ends---tokenize and pad on the way in, read
//! `sentence_embedding` on the way out. The files live under `$MODELS_DIR`;
//! nothing touches the network at inference time.
//!
//! Public API surface:
//!   - `Embedder`        --- owns and drives the ONNX session directly.
//!   - `EmbedderHandle`  --- async handle backed by a background worker thread;
//!                           use this in request handlers so ONNX inference never
//!                           blocks the async executor.
//!   - `Recipe`          --- the export's provenance, from `recipe.json`.

use crate::models;
use anyhow::{Context, Result, anyhow, ensure};
use ort::session::Session;
use ort::session::builder::{AutoDevicePolicy, GraphOptimizationLevel};
use ort::value::Tensor;
use tokenizers::{Encoding, Tokenizer, TruncationParams};

const QWEN_MODEL_DIR: &str = "Qwen3-Embedding-0.6B";

/// Width of `sentence_embedding`, and of the Neo4j `statement_embedding` index.
pub const DIMENSIONS: usize = 1024;

/// Qwen3 has no dedicated pad token. Padding with EOS is safe because the
/// attention mask hides it and the graph's last-token pooling reads the mask.
const PAD_TOKEN: &str = "<|endoftext|>";

/// Ceiling on one batch's attention scores (texts x heads x len^2 x f32), the
/// term that dominates memory as texts get long. A batch is padded to its
/// longest text, so `embed` groups texts of similar length under this budget.
/// A single text over budget still runs alone.
const ATTENTION_BUDGET_BYTES: usize = 1 << 30;

/// The export recipe `scripts/download-models.py` writes beside the weights as
/// `recipe.json`. An embedding Run records it, so a vector can be traced to
/// the model, upstream revision, and quantization that produced it.
#[derive(Clone, Debug)]
pub struct Recipe {
    /// Hugging Face model id, e.g. `Qwen/Qwen3-Embedding-0.6B`.
    pub model: String,
    /// Hugging Face commit the export was built from.
    pub revision: String,
    /// The whole recipe, re-serialized as compact JSON.
    pub json: String,
}

impl Recipe {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let json: serde_json::Value =
            serde_json::from_slice(bytes).context("recipe.json is not JSON")?;
        let field = |key: &str| {
            json[key]
                .as_str()
                .map(str::to_owned)
                .with_context(|| format!("recipe.json has no string `{key}`"))
        };
        Ok(Self {
            model: field("model")?,
            revision: field("revision")?,
            json: json.to_string(),
        })
    }
}

/// Drives the ONNX embedding session directly.
///
/// `Session::run` takes `&mut self`, so `Embedder::embed` does too: you
/// cannot call it from two threads at once. For concurrent access use
/// `EmbedderHandle`, which serializes requests through a dedicated blocking
/// thread so the async executor is never stalled.
pub struct Embedder {
    session: Session,
    tokenizer: Tokenizer,
    pad_id: u32,
    attention_heads: usize,
    recipe: Recipe,
}

impl Embedder {
    /// Load Qwen3-Embedding-0.6B from pre-downloaded files.
    pub fn new() -> Result<Self> {
        let qwen_dir = models::models_dir().join(QWEN_MODEL_DIR);
        tracing::info!("loading embedding model from {}", qwen_dir.display());

        let read = |name: &str| -> Result<Vec<u8>> {
            std::fs::read(qwen_dir.join(name))
                .with_context(|| format!("failed to read {QWEN_MODEL_DIR}/{name}"))
        };

        let recipe = Recipe::parse(&read("recipe.json")?)?;

        // An empty EP list does not mean CPU: ort turns on ONNX Runtime's
        // automatic device selection at `MaxEfficiency`, which on Apple
        // Silicon partitions the graph onto CoreML and fails on any batch
        // larger than one. `PreferCPU` selects the plain CPU EP, which also
        // keeps activations fp32 as the recipe assumes.
        let environment = ort::init()
            .with_name("embed")
            .with_telemetry(false)
            .build()
            .context("failed to create ONNX Runtime environment for embeddings")?;
        // `ort::Error<SessionBuilder>` isn't `Send + Sync`; see the note in
        // `transcription/diarize/segmentation.rs`.
        let session = Session::builder(&environment)
            .map_err(|e| anyhow!("failed to create session builder: {e}"))?
            .with_auto_device(AutoDevicePolicy::PreferCPU)
            .map_err(|e| anyhow!("failed to set device policy: {e}"))?
            .with_optimization_level(GraphOptimizationLevel::Level3)
            .map_err(|e| anyhow!("failed to set optimization level: {e}"))?
            // `model.onnx` names its weights file; it must be registered
            // under exactly that name.
            .with_external_initializer_file_in_memory(
                "model.onnx_data",
                read("model.onnx_data")?.into(),
            )
            .map_err(|e| anyhow!("failed to attach model.onnx_data: {e}"))?
            .commit_from_memory(&read("model.onnx")?)
            .context("failed to load embedding model")?;

        // Truncate only where the model's positions run out: RoPE was trained
        // to `max_position_embeddings`, and past it the vector is noise. The
        // limit counts the `<|endoftext|>` the post-processor appends;
        // truncation reserves room for it.
        let config: serde_json::Value =
            serde_json::from_slice(&read("config.json")?).context("config.json is not JSON")?;
        let max_tokens = config["max_position_embeddings"]
            .as_u64()
            .context("config.json has no integer `max_position_embeddings`")?
            as usize;
        let attention_heads = config["num_attention_heads"]
            .as_u64()
            .context("config.json has no integer `num_attention_heads`")?
            as usize;

        let mut tokenizer = Tokenizer::from_bytes(read("tokenizer.json")?)
            .map_err(|e| anyhow!("failed to parse tokenizer.json: {e}"))?;
        let pad_id = tokenizer
            .token_to_id(PAD_TOKEN)
            .with_context(|| format!("tokenizer has no {PAD_TOKEN} token"))?;
        // No tokenizer-side padding: `embed` groups texts by length first,
        // then `run` pads each group itself.
        tokenizer
            .with_padding(None)
            .with_truncation(Some(TruncationParams {
                max_length: max_tokens,
                ..Default::default()
            }))
            .map_err(|e| anyhow!("failed to configure truncation: {e}"))?;

        Ok(Self {
            session,
            tokenizer,
            pad_id,
            attention_heads,
            recipe,
        })
    }

    /// Embed a batch of texts. Returns one unit-length vector per input
    /// string, in input order.
    ///
    /// Texts are sorted by token count and run in groups under
    /// `ATTENTION_BUDGET_BYTES`, so one long answer pads only its neighbors
    /// in length, not every short text in the call. Regrouping is free: a
    /// vector does not depend on which texts shared its batch.
    pub fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>> {
        let encodings = self
            .tokenizer
            .encode_batch(texts.iter().map(String::as_str).collect(), true)
            .map_err(|e| anyhow!("tokenization failed: {e}"))?;

        let mut order: Vec<usize> = (0..encodings.len()).collect();
        order.sort_by_key(|&i| encodings[i].len());

        let mut vectors = vec![Vec::new(); encodings.len()];
        let mut start = 0;
        while start < order.len() {
            // Ascending order, so each text added sets the group's padded
            // length.
            let mut end = start + 1;
            while end < order.len()
                && self.attention_bytes(end + 1 - start, encodings[order[end]].len())
                    <= ATTENTION_BUDGET_BYTES
            {
                end += 1;
            }
            let group = &order[start..end];
            let group_vectors = self.run(group.iter().map(|&i| &encodings[i]).collect())?;
            for (&i, vector) in group.iter().zip(group_vectors) {
                vectors[i] = vector;
            }
            start = end;
        }
        Ok(vectors)
    }

    fn attention_bytes(&self, texts: usize, padded_len: usize) -> usize {
        texts * self.attention_heads * padded_len * padded_len * size_of::<f32>()
    }

    /// One forward pass over `encodings`, right-padded to the longest.
    /// Parity with sentence-transformers was checked on right padding (see
    /// `QWEN3_RECIPE` in `scripts/download-models.py`).
    fn run(&mut self, encodings: Vec<&Encoding>) -> Result<Vec<Vec<f32>>> {
        let padded_len = encodings.iter().map(|e| e.len()).max().unwrap_or(0);
        let shape = [encodings.len() as i64, padded_len as i64];
        // Both inputs are INT64 in the graph.
        let mut input_ids: Vec<i64> = Vec::with_capacity(encodings.len() * padded_len);
        let mut attention_mask: Vec<i64> = Vec::with_capacity(encodings.len() * padded_len);
        for encoding in &encodings {
            let pad = padded_len - encoding.len();
            input_ids.extend(encoding.get_ids().iter().map(|&id| i64::from(id)));
            input_ids.extend(std::iter::repeat_n(i64::from(self.pad_id), pad));
            attention_mask.extend(std::iter::repeat_n(1, encoding.len()));
            attention_mask.extend(std::iter::repeat_n(0, pad));
        }
        let input_ids = Tensor::from_array((shape, input_ids))
            .context("failed to build input_ids tensor")?;
        let attention_mask = Tensor::from_array((shape, attention_mask))
            .context("failed to build attention_mask tensor")?;

        let outputs = self
            .session
            .run(ort::inputs![
                "input_ids" => input_ids,
                "attention_mask" => attention_mask,
            ])
            .context("embedding failed")?;
        let (out_shape, data) = outputs
            .get("sentence_embedding")
            .context("embedding model has no \"sentence_embedding\" output")?
            .try_extract_tensor::<f32>()
            .context("failed to extract sentence_embedding")?;
        ensure!(
            out_shape[..] == [shape[0], DIMENSIONS as i64],
            "sentence_embedding has shape {out_shape:?}, expected [{}, {DIMENSIONS}]",
            shape[0]
        );

        Ok(data.chunks_exact(DIMENSIONS).map(<[f32]>::to_vec).collect())
    }

    /// The dimensionality of the embedding vectors.
    pub fn dimensions(&self) -> usize {
        DIMENSIONS
    }

    /// Provenance of the loaded export.
    pub fn recipe(&self) -> &Recipe {
        &self.recipe
    }
}
