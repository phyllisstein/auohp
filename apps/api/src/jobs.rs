//! Background jobs.
//!
//! An embedding `:Run` is a resumable pass over the statements in its scope.
//! Its work set is every in-scope statement whose vector predates the Run or
//! its own text; embedding a statement removes it from the work set, so the
//! Run needs no progress record of its own and closes when the set is empty.

use crate::neo4j::Db;
use crate::uid;
use anyhow::{Context, Result};
use auohp_core::embeddings::EmbedderHandle;
use chrono::{DateTime, FixedOffset};
use neo4rs::{BoltType, query};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

const GIT_HASH: &str = env!("AUOHP_GIT_HASH");

/// Statements read, embedded, and written per transaction.
const CHUNK: i64 = 64;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Scope {
    /// Every statement in one interview's transcripts, by interview uid.
    Interview(String),
    Corpus,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Trigger {
    Seed,
    Refresh,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbedStatements {
    pub scope: Scope,
    pub trigger: Trigger,
}

impl Scope {
    fn property(&self) -> &str {
        match self {
            Scope::Interview(uid) => uid,
            Scope::Corpus => "corpus",
        }
    }

    /// A MATCH binding `s` to every statement in scope.
    fn pattern(&self) -> &'static str {
        match self {
            Scope::Interview(_) => {
                "MATCH (:Interview {uid: $interview})-[:HAS_TRANSCRIPT]->(:Transcript)-[:CONTAINS]->(s:Statement)"
            }
            Scope::Corpus => "MATCH (s:Statement)",
        }
    }
}

impl Trigger {
    fn property(self) -> &'static str {
        match self {
            Trigger::Seed => "seed",
            Trigger::Refresh => "refresh",
        }
    }
}

#[derive(Deserialize)]
struct Pending {
    uid: String,
    text: String,
}

/// Open a Run for `job`, embed its work set until none is left, and close it
/// `done`, or `failed` on the first error.
pub async fn embed_statements(
    db: Db,
    embedder: Arc<EmbedderHandle>,
    job: EmbedStatements,
) -> Result<()> {
    let run = uid::generate();
    let recipe = embedder.recipe();
    db.run(
        query(
            "
            CREATE (:Run {
                uid: $uid,
                kind: 'embedding',
                model: $model,
                revision: $revision,
                recipe: $recipe,
                gitHash: $gitHash,
                trigger: $trigger,
                scope: $scope,
                status: 'running',
                startedAt: datetime()
            })
        ",
        )
        .param("uid", run.as_str())
        .param("model", recipe.model.as_str())
        .param("revision", recipe.revision.as_str())
        .param("recipe", recipe.json.as_str())
        .param("gitHash", GIT_HASH)
        .param("trigger", job.trigger.property())
        .param("scope", job.scope.property()),
    )
    .await
    .context("failed to open embedding run")?;
    tracing::info!(run, scope = job.scope.property(), trigger = job.trigger.property(), "embedding run opened");

    let outcome = drain(&db, &embedder, &job.scope, &run).await;
    let status = if outcome.is_ok() { "done" } else { "failed" };
    db.run(
        query(
            "
            MATCH (run:Run {uid: $uid})
            SET run.status = $status,
                run.finishedAt = datetime(),
                run.count = COUNT { (:Statement)-[:EMBEDDED_BY]->(run) }
        ",
        )
        .param("uid", run.as_str())
        .param("status", status),
    )
    .await
    .context("failed to close embedding run")?;
    tracing::info!(run, status, "embedding run closed");

    outcome
}

async fn drain(db: &Db, embedder: &EmbedderHandle, scope: &Scope, run: &str) -> Result<()> {
    let read = format!(
        "
        MATCH (run:Run {{uid: $run}})
        {pattern}
        WHERE s.embeddedAt IS NULL
           OR s.embeddedAt < run.startedAt
           OR s.updatedAt > s.embeddedAt
        WITH s LIMIT $chunk
        RETURN datetime() AS readAt, collect({{uid: s.uid, text: s.text}}) AS statements
    ",
        pattern = scope.pattern(),
    );

    loop {
        let mut q = query(&read).param("run", run).param("chunk", CHUNK);
        if let Scope::Interview(uid) = scope {
            q = q.param("interview", uid.as_str());
        }
        // `readAt` is a grouping key for `collect`, so an empty work set
        // yields no row at all rather than an empty list.
        let Some(row) = db.execute(q).await?.next().await? else {
            return Ok(());
        };

        // The vector reflects the text as of this read, not as of the write:
        // an edit that commits in between leaves `updatedAt > embeddedAt`,
        // which puts the statement back in the work set.
        let read_at: DateTime<FixedOffset> = row.get("readAt")?;
        let pending: Vec<Pending> = row.get("statements")?;

        let (uids, texts): (Vec<String>, Vec<String>) =
            pending.into_iter().map(|p| (p.uid, p.text)).unzip();
        let vectors = embedder.embed_background(texts).await?;
        let items: Vec<BoltType> = uids
            .into_iter()
            .zip(vectors)
            .map(|(uid, vector)| {
                BoltType::from(HashMap::from([
                    ("uid", BoltType::from(uid)),
                    ("vector", vector.into_iter().collect::<BoltType>()),
                ]))
            })
            .collect();
        let written = items.len();

        db.run(
            query(
                "
                MATCH (run:Run {uid: $run})
                UNWIND $items AS item
                MATCH (s:Statement {uid: item.uid})
                SET s.embedding = vector(item.vector, 1024, FLOAT64),
                    s.embeddedAt = $readAt
                WITH run, s
                OPTIONAL MATCH (s)-[old:EMBEDDED_BY]->(:Run)
                DELETE old
                WITH DISTINCT run, s
                CREATE (s)-[:EMBEDDED_BY]->(run)
            ",
            )
            .param("run", run)
            .param("items", items)
            .param("readAt", read_at),
        )
        .await?;
        tracing::debug!(run, written, "embedding chunk written");
    }
}
