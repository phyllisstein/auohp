mod error;
mod queue;
mod search;
mod transcription;

use crate::AppState;
use axum::{Router, routing::post};

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/upload-transcription",
            post(transcription::upload_transcription),
        )
        .route("/enqueue-embedding-job", post(queue::enqueue_embedding_job))
        .route("/search", post(search::execute_query))
}
