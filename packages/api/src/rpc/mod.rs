mod error;
mod transcription_upload;

use crate::AppState;
use axum::{Router, routing::post};

pub fn router() -> Router<AppState> {
    Router::new().route("/upload-transcription", post(transcription_upload::handle))
}
