use super::error::RpcError;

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
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{io, pin::pin};
use tokio::{fs::File, io::BufWriter};
use tokio_util::io::StreamReader;
use tracing::error;

#[derive(Serialize, Deserialize, Debug)]
pub struct UploadResponse {
    pub status: String,
    pub message: String,
    pub transcription: Option<Transcription>,
    pub metadata: Option<serde_json::Value>,
}

#[axum::debug_handler]
pub async fn upload_transcription(
    State(db): State<Db>,
    mut multipart: Multipart,
) -> Result<Json<UploadResponse>, RpcError> {
    db.run("RETURN 1").await?;

    let mut response = UploadResponse {
        status: "success".to_string(),
        message: "File uploaded successfully".to_string(),
        transcription: None,
        metadata: None,
    };

    while let Ok(Some(field)) = multipart.next_field().await {
        if let Some(file_name) = field.file_name() {
            let file_name = file_name.to_owned();

            let body_with_io_error = field.map_err(io::Error::other);
            let mut body_reader = pin!(StreamReader::new(body_with_io_error));

            let path = std::path::Path::new(UPLOADS_DIRECTORY).join(&file_name);
            let file = File::create(&path).await?;
            let mut file = BufWriter::new(file);
            tokio::io::copy(&mut body_reader, &mut file).await?;

            let doc = Document::open(path)?;

            let trans_parsed = parse_word_transcription(&doc)?;
            response.transcription = Some(trans_parsed);
        } else if let Some("metadata") = field.name() {
            let metadata_bytes = field.bytes().await?;
            let metadata_str = std::str::from_utf8(&metadata_bytes)?;
            let metadata_json: serde_json::Value = serde_json::from_str(metadata_str)?;
            println!("Received metadata: {:?}", metadata_json);
            response.metadata = Some(metadata_json);
        }
    }

    Ok(Json(response))
}
