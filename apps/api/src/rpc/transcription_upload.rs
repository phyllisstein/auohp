use crate::AppState;
use crate::UPLOADS_DIRECTORY;
use crate::neo4j::{Db, bolt_map};
use crate::transcription::{Transcription, parse_word_transcription};
use axum::{
    Json,
    extract::{Multipart, State},
    response::{IntoResponse, Response},
};
use futures_util::TryStreamExt;
use http::StatusCode;
use office_oxide::{Document, DocumentFormat};
use serde_json::json;
use std::{io, pin::pin};
use tokio::{fs::File, io::BufWriter};
use tokio_util::io::StreamReader;
use tracing::error;

pub struct TranscriptionError(anyhow::Error);

impl IntoResponse for TranscriptionError {
    fn into_response(self) -> Response {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Something went wrong: {}", self.0),
        )
            .into_response()
    }
}

impl<E> From<E> for TranscriptionError
where
    E: Into<anyhow::Error>,
{
    fn from(err: E) -> Self {
        Self(err.into())
    }
}

#[axum::debug_handler]
pub async fn handle(
    State(db): State<Db>,
    mut multipart: Multipart,
) -> Result<Json<Vec<Transcription>>, TranscriptionError> {
    db.run("RETURN 1").await?;

    let mut ts: Vec<Transcription> = Vec::new();

    while let Ok(Some(field)) = multipart.next_field().await {
        let file_name = if let Some(file_name) = field.file_name() {
            file_name.to_owned()
        } else {
            continue;
        };

        let body_with_io_error = field.map_err(io::Error::other);
        let mut body_reader = pin!(StreamReader::new(body_with_io_error));

        let path = std::path::Path::new(UPLOADS_DIRECTORY).join(&file_name);
        let file = File::create(&path).await?;
        let mut file = BufWriter::new(file);
        tokio::io::copy(&mut body_reader, &mut file).await?;

        let doc = Document::open(path)?;

        let trans = parse_word_transcription(&doc)?;

        ts.push(trans);
    }

    Ok(Json(ts))
}
