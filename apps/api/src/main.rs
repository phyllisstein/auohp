mod captions;
mod graphql;
mod jobs;
mod neo4j;
mod transcription;
mod uid;

use anyhow::Result;
use async_graphql::http::GraphiQLSource;
use async_graphql_axum::{GraphQLRequest, GraphQLResponse};
use auohp_core::embeddings::{Embedder, EmbedderHandle};
use axum::{
    BoxError, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::header,
    response::{Html, IntoResponse},
    routing::{get, post},
};
use futures_util::{Stream, TryStreamExt};
use http::StatusCode;
use rustls::crypto::{CryptoProvider, aws_lc_rs};
use std::sync::Arc;
use std::time::Duration;
use std::{io, pin::pin};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::oneshot;
use tokio::{fs::File, io::BufWriter};
use tokio_util::io::StreamReader;
use tower::ServiceBuilder;
use tower_http::{cors::CorsLayer, trace::TraceLayer};
use tracing::{error, info};
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

const UPLOADS_DIRECTORY: &str = "assets/uploads";

// The GraphQL handler receives two arguments:
//
//   State(schema)  ---axum's dependency-injection mechanism. The schema is
//                     stored in the Router via .with_state() and extracted
//                     here with State<T>. The destructuring syntax
//                     `State(schema)` unwraps the newtype wrapper in one step.
//
//   req            ---the incoming GraphQL request, deserialized from JSON
//                     by async-graphql-axum.
async fn graphql_handler(
    State(schema): State<graphql::AppSchema>,
    req: GraphQLRequest,
) -> GraphQLResponse {
    schema.execute(req.into_inner()).await.into()
}

#[tokio::main]
async fn main() -> Result<()> {
    CryptoProvider::install_default(aws_lc_rs::default_provider())
        .map_err(|_| anyhow::anyhow!("default crypto provider already installed"))?;

    // Tracing goes to stderr so structured logs don't mix with any stdout
    // output (e.g. health-check scripts that parse the server's stdout).
    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| format!("{}=debug", env!("CARGO_CRATE_NAME")).into()),
        )
        .with(tracing_subscriber::fmt::layer().with_writer(std::io::stderr))
        .init();

    // In Docker the .env file is mounted as a secret at this path.
    // In local dev, fall back to a .env file in the working directory.
    dotenvy::from_path("/run/secrets/environment").ok();
    dotenvy::dotenv().ok();

    // Read connection parameters from the environment, with the same defaults
    // used by the TypeScript packages in this monorepo.
    let neo4j_uri = std::env::var("NEO4J_URI").unwrap_or_else(|_| "neo4j://neo4j:7687".to_string());
    let neo4j_user = std::env::var("NEO4J_USERNAME").unwrap_or_else(|_| "neo4j".to_string());
    let neo4j_password = std::env::var("NEO4J_PASSWORD").unwrap_or_else(|_| "neo4j".to_string());
    let neo4j_database = std::env::var("NEO4J_DATABASE").unwrap_or_else(|_| "neo4j".to_string());

    let db = neo4j::connect(&neo4j_uri, &neo4j_user, &neo4j_password, &neo4j_database).await?;
    info!("connected to Neo4j at {neo4j_uri}");

    // Ensure the vector index exists for semantic search over Statement
    // embeddings. IF NOT EXISTS makes this idempotent across restarts.

    db.run(neo4rs::query(
        "CREATE VECTOR INDEX statementEmbedding IF NOT EXISTS
         FOR (s:Statement) ON s.embedding
         OPTIONS {indexConfig: {
           `vector.dimensions`: 1024,
           `vector.similarity_function`: 'cosine',
           `vector.quantization.type`: 'none'
         }}",
    ))
    .await?;

    db.run(neo4rs::query(
        "
        CREATE FULLTEXT INDEX statementSearchText IF NOT EXISTS
        FOR (s:Statement) ON EACH [s.text]
        OPTIONS {indexConfig: {
            `fulltext.analyzer`: 'english',
            `fulltext.eventually_consistent`: true
        }}
    ",
    ))
    .await?;
    info!("ensured searchable text Statement index");

    // Plain index, not a uniqueness constraint: Aura may hold duplicate uids.
    db.run(neo4rs::query(
        "CREATE INDEX statement_uid IF NOT EXISTS FOR (s:Statement) ON (s.uid)",
    ))
    .await?;
    info!("ensured Statement uid index");

    db.run(neo4rs::query(
        "CREATE CONSTRAINT run_uid IF NOT EXISTS FOR (r:Run) REQUIRE r.uid IS UNIQUE",
    ))
    .await?;
    info!("ensured Run uid constraint");

    let embedder = Embedder::new().expect("failed to load embedding model");
    info!("loaded embedding model ({}-dim)", &embedder.dimensions());
    let embed_handler = std::sync::Arc::new(EmbedderHandle::new(embedder));

    let jobs_db = std::env::var("JOBS_DB_PATH").unwrap_or_else(|_| "jobs.sqlite".to_string());
    let queue = jobs::open(&jobs_db).await?;
    info!("opened job queue at {jobs_db}");

    let (stop_workers, workers_stopped) = oneshot::channel::<()>();
    let workers = tokio::spawn(jobs::work(
        queue.clone(),
        Arc::clone(&db),
        Arc::clone(&embed_handler),
        workers_stopped,
    ));

    let captions_db = Arc::clone(&db);
    let schema = graphql::build_schema(db, embed_handler, queue);

    tokio::fs::create_dir_all(UPLOADS_DIRECTORY)
        .await
        .map_err(|e| {
            error!(error = %e, "failed to create tmp directory");
            e
        })?;

    let app =
        Router::new()
            .route("/health", get(|| async { "ok" }))
            .route(
                "/interview/{interview_number}/vtt",
                get(async move |Path(interview_number): Path<i64>| {
                    match crate::captions::generate_vtt(&captions_db, interview_number).await {
                        Ok(vtt) => ([(header::CONTENT_TYPE, "text/vtt")], vtt).into_response(),
                        Err(e) => {
                            error!(interview_number, error = %e, "failed to generate captions");
                            StatusCode::INTERNAL_SERVER_ERROR.into_response()
                        }
                    }
                }),
            )
            .route("/upload-transcription", post(handle_upload_transcription))
            // GET  /graphql --> serves the GraphiQL interactive IDE, so you can
            //                  explore the schema and test queries from a browser.
            // POST /graphql --> the actual GraphQL execution endpoint.
            //
            // GraphiQLSource generates a self-contained HTML page that talks to
            // the POST endpoint. It's baked into async-graphql behind the
            // "graphiql" feature flag.
            .route(
                "/graphql",
                get(|| async {
                    Html(
                        GraphiQLSource::build()
                            .endpoint("/graphql")
                            .title("AUOHP GraphQL")
                            .finish(),
                    )
                })
                .post(graphql_handler),
            )
            .layer(
                ServiceBuilder::new()
                    .layer(TraceLayer::new_for_http())
                    .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
                    .layer(CorsLayer::permissive()),
            )
            // with_state() makes `schema` available to any handler that
            // declares a State<AppSchema> parameter.
            .with_state(schema);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:6060").await?;
    info!("listening on {}", listener.local_addr()?);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    info!("HTTP server drained; exiting");

    let _ = stop_workers.send(());
    if tokio::time::timeout(WORKER_GRACE, workers).await.is_ok() {
        info!("workers stopped");
        return Ok(());
    }

    // A Run outlasts docker's 3s stop window, and dropping the runtime would
    // still wait out the embedder's current batch. Exiting now abandons the
    // task unacked; the next boot's worker re-enqueues it once this boot's
    // worker misses its heartbeats.
    info!("abandoned in-flight embedding task; it resumes after restart");
    std::process::exit(0);
}

/// Long enough for an idle worker to flush its acks.
const WORKER_GRACE: Duration = Duration::from_millis(500);

// develop.sh and `docker stop` send SIGTERM; a terminal sends SIGINT.
async fn shutdown_signal() {
    let mut terminate = signal(SignalKind::terminate()).expect("failed to install SIGTERM handler");
    let name = tokio::select! {
        result = tokio::signal::ctrl_c() => {
            result.expect("failed to install SIGINT handler");
            "SIGINT"
        }
        _ = terminate.recv() => "SIGTERM",
    };
    info!("received {name}; draining HTTP connections");
}

async fn handle_upload_transcription(mut multipart: Multipart) -> Result<(), StatusCode> {
    while let Ok(Some(field)) = multipart.next_field().await {
        let file_name = if let Some(file_name) = field.file_name() {
            file_name.to_owned()
        } else {
            continue;
        };

        let body_with_io_error = field.map_err(io::Error::other);
        let mut body_reader = pin!(StreamReader::new(body_with_io_error));

        let path = std::path::Path::new(UPLOADS_DIRECTORY).join(&file_name);
        let mut file = BufWriter::new(File::create(&path).await.map_err(|e| {
            error!(file_name = %file_name, error = %e, "failed to create file");
            StatusCode::INTERNAL_SERVER_ERROR
        })?);
        let mut file = tokio::fs::File::create(&path).await.map_err(|e| {
            error!(file_name = %file_name, error = %e, "failed to create file");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
        tokio::io::copy(&mut body_reader, &mut file)
            .await
            .map_err(|e| {
                error!(file_name = %file_name, error = %e, "failed to write file");
                StatusCode::INTERNAL_SERVER_ERROR
            })?;
    }

    Ok(())
}
