//! Transcription pipeline: orchestrates audio decoding --> VAD --> Whisper ASR
//! --> speaker diarization into word-timed, speaker-labeled segments.

use super::audio;
use super::config::TranscribeConfig;
use super::diarize;
use super::diarize::segmentation;
use super::types::*;
use super::whisper;
use crate::models;
use anyhow::{Context, Result};
use std::path::Path;

/// Run the transcription pipeline on an audio/video file.
///
/// Returns Whisper segments with per-word timestamps from DTW, each labeled
/// with a speaker turn from diarization when `cfg.diarize.enabled` (the
/// default). Diarization only assigns turn-level labels (`SPEAKER_00`,
/// `SPEAKER_01`, ...) --- mapping those labels to real names is still a job
/// for the manual labeling UI.
///
/// This is blocking (Whisper and diarization are both CPU-bound). Call from
/// `tokio::task::spawn_blocking` to avoid stalling the async runtime.
pub fn run(input_path: &Path) -> Result<TranscriptionResult> {
    run_with(input_path, &TranscribeConfig::default())
}

/// Run the pipeline under an explicit configuration.
///
/// Every tunable knob arrives through `cfg`, so a run is described completely by
/// this value plus a git SHA. That is what keeps the experiment ledger honest:
/// a parameter reachable only by editing source would make the recorded manifest
/// a description of something other than the code that ran.
pub fn run_with(input_path: &Path, cfg: &TranscribeConfig) -> Result<TranscriptionResult> {
    let decoded = audio::decode_file_with(input_path, &cfg.audio)
        .with_context(|| format!("failed to decode {}", input_path.display()))?;

    tracing::debug!(
        "Audio: {} Hz / {} ch source -> {} samples at {} Hz mono ({:.1}s){}",
        decoded.source_sample_rate,
        decoded.source_channels,
        decoded.samples.len(),
        decoded.sample_rate,
        decoded.samples.len() as f64 / decoded.sample_rate as f64,
        if decoded.source_sample_rate == decoded.sample_rate && decoded.source_channels == 1 {
            "  [transform chain bypassed]"
        } else {
            ""
        }
    );

    // Load the model *after* decoding, and keep it that way.
    //
    // This looks like incidental ordering and is a memory constraint. Decoding a
    // 2.6-hour stereo master peaks around 3.8 GB; the model side --- weights
    // 3094 MB, kv 343 MB, compute buffers 861 MB, DTW arena 128 MB --- is about
    // 4.4 GB. Sequenced, peak is roughly 5.0 GB because the interleaved buffer is
    // freed before the weights arrive. Overlapped, it is 8.2 GB.
    //
    // On CUDA that distinction is invisible: the model lives in VRAM and the
    // decode buffer in host RAM, two separate pools. Inference here is on Apple
    // Silicon, where unified memory means one pool, and 8 GB is a shipping
    // configuration. So hoisting this above the decode to fail fast on a missing
    // model --- a reasonable thing to want --- would cost 3.2 GB of headroom on
    // the hardware that matters. Validate the model *path* early if that is the
    // goal; do not load the weights early.
    //
    // All models live under $MODELS_DIR, pre-downloaded by download-models.py.
    let models_dir = models::models_dir();

    let (whisper_segments, diarized) = std::thread::scope(|s| {
        let whisper_thread = s.spawn(|| {
            let mut whisper_model = whisper::load_model(
                &models_dir.join(whisper::MODEL_FILE),
                &models_dir.join(whisper::VAD_MODEL_FILE),
            )?;
            whisper::transcribe(&mut whisper_model, &decoded.samples, cfg)
        });

        let diarize_thread = s.spawn(|| {
            if cfg.diarize.enabled {
                diarize::diarize(
                    &decoded.samples,
                    decoded.sample_rate,
                    &models_dir.join(segmentation::MODEL_FILE),
                    &models_dir.join(diarize::EMBEDDING_MODEL_FILE),
                    cfg.diarize.merge_threshold,
                )
            } else {
                Ok(Vec::new())
            }
        });

        let w_res = whisper_thread.join().unwrap()?;
        let d_res = diarize_thread.join().unwrap()?;
        Ok::<_, anyhow::Error>((w_res, d_res))
    })?;

    let segments: Vec<Segment> = whisper_segments
        .into_iter()
        .map(|s| Segment {
            // `dominant_speaker` borrows its answer out of `diarized`, so the
            // owned `String` the caption editor's schema wants is allocated
            // here and only for the segments that actually matched --- an
            // unmatched segment stays `None`, which is that editor's existing
            // signal that a speaker still needs a human label.
            speaker: diarize::dominant_speaker(s.start, s.end, &diarized).map(str::to_owned),
            text: s.text,
            start_time: s.start,
            end_time: s.end,
            words: s.words,
        })
        .collect();

    let speaker_segments = merge_speaker_segments(segments);

    Ok(speaker_segments.into())
}

fn merge_speaker_segments(segments: Vec<Segment>) -> Vec<Segment> {
    let mut merged: Vec<Segment> = Vec::with_capacity(segments.len());

    for segment in segments {
        match merged.last_mut() {
            Some(running) if running.speaker == segment.speaker => {
                running.end_time = segment.end_time;
                running.text.push(' ');
                running.text.push_str(&segment.text);
                running.words.extend(segment.words);
            }
            _ => merged.push(segment),
        }
    }

    merged
}

#[cfg(test)]
mod tests {
    use super::*;
    use asserting::prelude::*;

    #[test]
    fn test_speaker_segments() {
        let segments = vec![
            Segment {
                speaker: Some("SPEAKER_00".to_string()),
                text: "Hello, world!".to_string(),
                start_time: 0.0,
                end_time: 2.0,
                words: vec![
                    Word {
                        start_time: 0.0,
                        end_time: 1.0,
                        word: "Hello,".to_string(),
                        p: 0.0,
                    },
                    Word {
                        start_time: 1.0,
                        end_time: 2.0,
                        word: "world!".to_string(),
                        p: 0.0,
                    },
                ],
            },
            Segment {
                speaker: Some("SPEAKER_00".to_string()),
                text: "Cello, world!".to_string(),
                start_time: 2.0,
                end_time: 4.0,
                words: vec![
                    Word {
                        start_time: 2.0,
                        end_time: 3.0,
                        word: "Cello,".to_string(),
                        p: 0.0,
                    },
                    Word {
                        start_time: 3.0,
                        end_time: 4.0,
                        word: "world!".to_string(),
                        p: 0.0,
                    },
                ],
            },
            Segment {
                speaker: Some("SPEAKER_01".to_string()),
                text: "Hi".to_string(),
                start_time: 4.0,
                end_time: 5.0,
                words: vec![Word {
                    start_time: 4.0,
                    end_time: 5.0,
                    word: "Hi".to_string(),
                    p: 0.0,
                }],
            },
        ];

        let merged_segments = merge_speaker_segments(segments);

        assert_that!(merged_segments.clone()).has_length(2);
        assert_that!(&merged_segments[0].speaker).is_equal_to(&Some("SPEAKER_00".to_string()));
        assert_that!(&merged_segments[0].text).is_equal_to("Hello, world! Cello, world!");
        assert_that!(&merged_segments[0].words).has_length(4);
        assert_that!(merged_segments[0].start_time).is_equal_to(0.0);
        assert_that!(merged_segments[0].end_time).is_equal_to(4.0);
        assert_that!(&merged_segments[1].speaker).is_equal_to(&Some("SPEAKER_01".to_string()));
        assert_that!(&merged_segments[1].text).is_equal_to("Hi");
    }
}
