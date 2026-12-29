//! Background jobs.
//!
//! Embedding work goes through a durable apalis queue kept in SQLite. Each task
//! drives one embedding `:Run`, a resumable pass over the statements in its
//! scope. Its work set is every in-scope statement whose vector predates the
//! Run or its own text; embedding a statement removes it from the work set, so
//! the Run needs no progress record of its own and closes when the set is empty.
//!
//! A task whose process dies mid-Run stays locked to that process's worker
//! until a live worker sees the dead one miss its heartbeats and re-enqueues
//! it. The retry reopens the same Run, keyed by task id, so the Run keeps its
//! `startedAt` and the statements it already embedded stay out of its work set.

use crate::neo4j::Db;
use crate::uid;
use anyhow::{Context, Result};
use apalis::prelude::*;
use apalis_sqlite::{Config, SqliteConnectOptions, SqlitePool, SqliteStorage};
use auohp_core::embeddings::EmbedderHandle;
use neo4rs::{BoltType, query};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::sync::oneshot;

// FIXME: Replace with jiff after implementing `jiff::ZonedDateTime` for
// `neo4rs::BoltType`.
use chrono::{DateTime, FixedOffset};

const GIT_HASH: &str = env!("AUOHP_GIT_HASH");

/// Named explicitly: apalis defaults to the job's `type_name`, so a rename
/// would strand queued rows.
const QUEUE: &str = "embed-statements";

/// Failed attempts before a Run closes `failed`. Counted on the Run, because
/// apalis's attempt count also rises each time a restart orphans the task.
const MAX_FAILURES: i64 = 5;

/// apalis stops refetching a failed task whose attempts reach this, so it sits
/// out of reach and `MAX_FAILURES` decides. apalis-sqlite stores it as `i64`,
/// where `usize::MAX` would wrap to -1 and block every retry.
const MAX_ATTEMPTS: usize = i64::MAX as usize;

/// Heartbeat and empty-queue poll interval. A worker silent for two heartbeats
/// is presumed dead and its task re-enqueued.
const HEARTBEAT: Duration = Duration::from_secs(5);

/// Statements read, embedded, and written per transaction.
const CHUNK: i64 = 64;

pub type Queue = SqliteStorage<EmbedStatements>;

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

/// Open the queue at `path`, creating and migrating it as needed.
pub async fn open(path: &str) -> Result<Queue> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true);
    let pool = SqlitePool::connect_with(options)
        .await
        .with_context(|| format!("failed to open job queue at {path}"))?;
    SqliteStorage::setup(&pool)
        .await
        .context("failed to migrate job queue")?;
    let config = Config::default()
        .queue(QUEUE)
        .batch_size(1)
        .heartbeat_interval(HEARTBEAT);
    Ok(SqliteStorage::new(&pool).with_config(config))
}

/// Queue `job`, returning once its row is committed.
pub async fn push(queue: &Queue, job: EmbedStatements) -> Result<()> {
    let task = TaskBuilder::new(job).max_attempts(MAX_ATTEMPTS).build();
    queue
        .clone()
        .push_task(task)
        .await
        .context("failed to queue embedding task")
}

/// Run the embed worker until `stop` fires. Stopping waits on an in-flight
/// task, so the caller bounds that wait.
pub async fn work(
    queue: Queue,
    db: Db,
    embedder: Arc<EmbedderHandle>,
    stop: oneshot::Receiver<()>,
) {
    // apalis refuses a worker name whose last heartbeat is recent, which a
    // quick restart would hit, so every boot registers a fresh one.
    let name = format!("{QUEUE}-{}", uid::generate());
    let registered = AtomicBool::new(false);
    let worker = WorkerBuilder::new(name)
        .backend(queue)
        .concurrency(1)
        .data(db)
        .data(embedder)
        .on_event(move |worker, event| match event {
            // The first heartbeat follows registration; the rest are noise.
            Event::HeartBeat if !registered.swap(true, Ordering::Relaxed) => {
                tracing::info!(worker = worker.name(), "embed worker registered");
            }
            Event::Error(error) => {
                tracing::error!(worker = worker.name(), %error, "embed task failed");
            }
            _ => {}
        })
        .build(embed_statements);

    let stop = async move {
        let _ = stop.await;
        Ok::<_, std::io::Error>(())
    };
    if let Err(error) = worker.run_until(stop).await {
        tracing::error!(%error, "embed worker exited");
    }
}

/// Open or reopen this task's Run and embed its work set until none is left.
/// A failure leaves the Run running for apalis to retry until the Run has
/// failed `MAX_FAILURES` times; then it closes `failed` and the task aborts.
async fn embed_statements(
    job: EmbedStatements,
    task: TaskId,
    attempt: Attempt,
    db: Data<Db>,
    embedder: Data<Arc<EmbedderHandle>>,
) -> Result<(), BoxDynError> {
    let task = task.to_string();
    let error = match resume(&db, &embedder, &job, &task, attempt.current()).await {
        Ok(()) => return Ok(close(&db, &task, "done").await?),
        Err(error) => error,
    };

    match record_failure(&db, &task).await {
        Ok(failures) if failures >= MAX_FAILURES => {
            close(&db, &task, "failed").await?;
            Err(AbortError::new(error).into())
        }
        // A failure the Run couldn't record retries uncounted; it most likely
        // shares the outage that caused it.
        _ => Err(error.into()),
    }
}

/// Count one failed attempt against the task's Run, returning the total.
async fn record_failure(db: &Db, task: &str) -> Result<i64> {
    let row = db
        .execute(
            query(
                "
                MATCH (run:Run {apalisTaskId: $task})
                SET run.failures = coalesce(run.failures, 0) + 1
                RETURN run.failures AS failures
            ",
            )
            .param("task", task),
        )
        .await?
        .next()
        .await?
        .context("no embedding run for task")?;
    Ok(row.get("failures")?)
}

async fn close(db: &Db, task: &str, status: &str) -> Result<()> {
    db.run(
        query(
            "
            MATCH (run:Run {apalisTaskId: $task})
            SET run.status = $status,
                run.finishedAt = datetime(),
                run.count = COUNT { (:Statement)-[:EMBEDDED_BY]->(run) }
        ",
        )
        .param("task", task)
        .param("status", status),
    )
    .await
    .context("failed to close embedding run")?;
    tracing::info!(task, status, "embedding run closed");
    Ok(())
}

async fn resume(
    db: &Db,
    embedder: &EmbedderHandle,
    job: &EmbedStatements,
    task: &str,
    attempt: usize,
) -> Result<()> {
    let recipe = embedder.recipe();
    let row = db
        .execute(
            query(
                "
                MERGE (run:Run {apalisTaskId: $task})
                ON CREATE SET
                    run.uid = $uid,
                    run.kind = 'embedding',
                    run.model = $model,
                    run.revision = $revision,
                    run.recipe = $recipe,
                    run.gitHash = $gitHash,
                    run.trigger = $trigger,
                    run.scope = $scope,
                    run.startedAt = datetime()
                SET run.status = 'running',
                    run.finishedAt = null
                RETURN run.uid AS uid
            ",
            )
            .param("task", task)
            .param("uid", uid::generate())
            .param("model", recipe.model.as_str())
            .param("revision", recipe.revision.as_str())
            .param("recipe", recipe.json.as_str())
            .param("gitHash", GIT_HASH)
            .param("trigger", job.trigger.property())
            .param("scope", job.scope.property()),
        )
        .await?
        .next()
        .await?
        .context("failed to open embedding run")?;
    let run: String = row.get("uid")?;
    tracing::info!(
        run,
        task,
        attempt,
        scope = job.scope.property(),
        trigger = job.trigger.property(),
        "embedding run opened"
    );

    drain(db, embedder, &job.scope, &run).await
}

#[derive(Deserialize)]
struct Pending {
    uid: String,
    text: String,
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
