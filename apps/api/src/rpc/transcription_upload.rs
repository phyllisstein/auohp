use crate::AppState;
use crate::UPLOADS_DIRECTORY;
use crate::neo4j::{Db, bolt_map};
use axum::extract::{Multipart, State};
use futures_util::TryStreamExt;
use http::StatusCode;
use std::{io, pin::pin};
use tokio::{fs::File, io::BufWriter};
use tokio_util::io::StreamReader;
use tracing::error;

pub async fn handle(State(db): State<Db>, mut multipart: Multipart) -> Result<(), StatusCode> {
    db.run("RETURN 1")
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    while let Ok(Some(field)) = multipart.next_field().await {
        let file_name = if let Some(file_name) = field.file_name() {
            file_name.to_owned()
        } else {
            continue;
        };

        let body_with_io_error = field.map_err(io::Error::other);
        let mut body_reader = pin!(StreamReader::new(body_with_io_error));

        let path = std::path::Path::new(UPLOADS_DIRECTORY).join(&file_name);
        let file = File::create(&path).await.map_err(|e| {
            error!(file_name = %file_name, error = %e, "failed to create file");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
        let mut file = BufWriter::new(file);
        tokio::io::copy(&mut body_reader, &mut file)
            .await
            .map_err(|e| {
                error!(file_name = %file_name, error = %e, "failed to write file");
                StatusCode::INTERNAL_SERVER_ERROR
            })?;
    }

    Ok(())
}
