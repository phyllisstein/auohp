mod error;
mod transcription;

use crate::AppState;
use axum::{Router, routing::post};

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/upload-transcription",
        post(transcription::upload_transcription),
    )
}
