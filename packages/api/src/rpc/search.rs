use crate::EmbedHandler;
// FIXME: Factor async-graphql schema into domain entities
use crate::graphql::nodes::{Person, Statement, StatementNode};
use crate::neo4j::Db;

use super::error::RpcError;

use anyhow::{Context, Result, anyhow};
use axum::extract::{Json, State};
use neo4rs::{BoltType, query};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Arguments {
    pub query: String,
    #[serde(default)]
    pub limit: Option<i64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResult {
    pub hits: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Hit {
    pub statement: Statement,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchResponse {
    pub hits: Vec<Hit>,
}

pub async fn execute_query(
    State(db): State<Db>,
    State(embedder): State<EmbedHandler>,
    Json(args): Json<Arguments>,
) -> Result<Json<SearchResponse>, RpcError> {
    let mut hits: Vec<Hit> = Vec::new();

    if args.query.is_empty() {
        return Ok(Json(SearchResponse { hits }));
    }

    let texts = vec![args.query.clone()];
    let vector: Vec<f32> = embedder
        .embed(texts.clone())
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("embedding produced no vectors"))?;

    let vector_bolt: Vec<BoltType> = vector.iter().map(|&v| BoltType::from(v as f64)).collect();
    let limit = args.limit.unwrap_or(15 as i64);

    let mut rows = db
        .execute(
            query(include_str!("../cypher/wrrf-search.cypher"))
                .param("query", args.query)
                .param("queryVector", vector_bolt)
                .param("finalK", limit)
                .param("sourceK", limit * 10),
        )
        .await?;

    while let Some(row) = rows.next().await? {
        let interview = row.get::<serde_json::Value>("interview")?;
        let span: neo4rs::Relation = row.get("span")?;
        let statement_node = row.get::<StatementNode>("statement")?;

        // FIXME: This is queried along the
        // (:Interview)-[:INTERVIEWS]->(:Person)
        // walk. It ignores diarization turns and statement-level speaker
        // attribution.
        let narrator = row.get::<Person>("narrator")?;

        hits.push(Hit {
            statement: Statement {
                uid: statement_node.uid,
                text: statement_node.text,
                narrator: Some(narrator),
                start_time: Some(span.get("startTime")?),
                end_time: Some(span.get("endTime")?),
                words: statement_node.words,
            },
        })
    }

    Ok(Json(SearchResponse { hits }))
}
