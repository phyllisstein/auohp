//! The process's one ONNX Runtime environment.
//!
//! ort allows a single `Environment` per process, ever: once one has been
//! built, `ort::init().build()` fails, even after the first is dropped. Every
//! session here (embeddings, diarization) borrows this one instead.
//!
//! It carries no execution providers. Device choice is per session, since
//! the embedder wants CPU and diarization wants CoreML/CUDA when available.

use anyhow::{Context, Result};
use ort::environment::Environment;
use std::sync::{Mutex, PoisonError};

/// The shared environment, built on first use and never dropped.
///
/// A `Mutex` rather than a `OnceLock`, because building can fail and
/// `OnceLock::get_or_try_init` is unstable; the lock also stops two threads
/// from racing to build and one losing to "only one environment is allowed".
pub fn environment() -> Result<Environment> {
    static ENVIRONMENT: Mutex<Option<Environment>> = Mutex::new(None);
    let mut slot = ENVIRONMENT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(environment) = slot.as_ref() {
        return Ok(environment.clone());
    }
    let environment = ort::init()
        .with_name("auohp")
        .with_telemetry(false)
        .build()
        .context("failed to create ONNX Runtime environment")?;
    *slot = Some(environment.clone());
    Ok(environment)
}
