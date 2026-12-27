mod transcription_upload;

use axum::{Router, routing::post};

pub fn router<S>() -> Router<S>
where
    S: Clone + Send + Sync + 'static,
{
    Router::new().route("/upload-transcription", post(transcription_upload::handle))
}
