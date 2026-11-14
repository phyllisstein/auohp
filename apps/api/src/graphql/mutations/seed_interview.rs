use crate::graphql::queries::interviews::Interview;
use crate::jobs::{self, EmbedStatements, Scope, Trigger};
use crate::neo4j::Db;
use crate::uid;
use async_graphql::{Context, Enum, InputObject, SimpleObject};
use neo4rs::{BoltMap, BoltString, BoltType, query};
use serde::{Deserialize, Serialize};

/// Build a BoltMap from string-key / BoltType-value pairs.
fn bolt_map(pairs: Vec<(&str, BoltType)>) -> BoltType {
    let map: BoltMap = pairs
        .into_iter()
        .map(|(k, v)| (BoltString::from(k), v))
        .collect();
    BoltType::Map(map)
}

// ---------------------------------------------------------------------------
// Input types
// ---------------------------------------------------------------------------

/// Top-level input for the `seedInterview` mutation.
#[derive(InputObject)]
pub struct SeedInterviewInput {
    /// Interview number in the AUOHP archive (e.g. 25, 64, 82).
    pub number: i64,
    /// ISO 8601 date string, e.g. "2003-05-05".
    pub date: String,
    /// Display name for the narrator (e.g. "Lei Chou").
    pub narrator: String,
    /// Maps diarization labels to person names and roles.
    /// Optional --- omit when speaker labels are not yet assigned.
    pub speakers: Option<Vec<SpeakerMappingInput>>,
    /// JSON string of transcript segments.
    pub segments: String,
    /// Optional asset URLs associated with the interview.
    pub assets: Option<InterviewAssetsInput>,
    /// Overwrite transcriptions matching this interview
    #[graphql(default = false)]
    pub overwrite: bool,
}

/// Maps a diarization speaker label to a person and their role.
#[derive(InputObject, Clone)]
pub struct SpeakerMappingInput {
    /// Diarization label from the transcription pipeline (e.g. "SPEAKER_00").
    pub tag: String,
    /// The person's display name (e.g. "Jim Hubbard").
    pub name: String,
    /// The role this person plays in this interview.
    pub role: Option<SpeakerRole>,
    /// Match a preexisting person, or manually set their UID
    pub uid: Option<String>,
}

impl From<SpeakerMappingInput> for BoltType {
    fn from(speaker_mapping: SpeakerMappingInput) -> BoltType {
        let mut pairs = vec![
            ("tag", BoltType::from(speaker_mapping.tag)),
            ("name", BoltType::from(speaker_mapping.name)),
        ];

        match speaker_mapping.role {
            Some(SpeakerRole::Narrator) => {
                pairs.push(("role", BoltType::from("Narrator")));
            }
            Some(SpeakerRole::Interviewer) => {
                pairs.push(("role", BoltType::from("Interviewer")));
            }
            None => {}
        };

        if let Some(uid) = speaker_mapping.uid {
            pairs.push(("uid", BoltType::from(uid)));
        }

        bolt_map(pairs)
    }
}

/// Whether a speaker is an interviewer or the narrator.
#[derive(Enum, Copy, Clone, Eq, PartialEq, Deserialize, Serialize, Debug)]
pub enum SpeakerRole {
    Interviewer,
    Narrator,
}

/// A single transcript segment from the transcription pipeline.
#[derive(InputObject, Deserialize)]
pub struct TranscriptSegmentInput {
    /// Transcribed text for this segment.
    pub text: String,
    /// Start time in seconds from the beginning of the recording.
    pub start_time: f64,
    /// End time in seconds.
    pub end_time: f64,
    /// Speaker label (e.g. "SPEAKER_00"). Optional --- omit when not yet assigned.
    pub speaker: Option<String>,
    /// Per-word timing data. Optional---some segments may lack word alignment.
    pub words: Option<Vec<WordTimingInput>>,
}

struct TranscriptSegment {
    input: TranscriptSegmentInput,
    uid: String,
}

/// Word-level timing from the transcription pipeline.
#[derive(InputObject, Serialize, Deserialize)]
pub struct WordTimingInput {
    pub word: String,
    pub start: f64,
    pub end: f64,
    /// Confidence score (0.0–1.0). Optional.
    pub p: Option<f64>,
}

/// Optional media assets to attach to the interview.
#[derive(InputObject)]
pub struct InterviewAssetsInput {
    pub vimeo_id: Option<String>,
}

// ---------------------------------------------------------------------------
// Payload (return type)
// ---------------------------------------------------------------------------

/// Returned by `seedInterview` to confirm what was created.
#[derive(SimpleObject)]
pub struct SeedInterviewPayload {
    pub interview: Interview,
    pub statement_count: i64,
    pub transcript_uid: String,
    /// Whether the embedding task's row is committed to the job queue. Vector
    /// search results for this interview are not available until that task
    /// completes.
    pub embeddings_queued: bool,
}

// ---------------------------------------------------------------------------
// Resolver
// ---------------------------------------------------------------------------

pub async fn seed_interview(
    ctx: &Context<'_>,
    input: SeedInterviewInput,
) -> async_graphql::Result<SeedInterviewPayload> {
    let db = ctx.data::<Db>()?;

    // Wrap the entire seed operation in a single Neo4j transaction.
    //
    // neo4rs::Txn holds one Bolt connection from the pool for the duration
    // of the transaction. All writes go through `txn.run()` instead of
    // `db.run()`, so they share a single server-side transaction context.
    // If anything fails, dropping `txn` without calling `.commit()` causes
    // an implicit ROLLBACK---no partial interview gets left behind.
    //
    // Rust enforces this at the type level: `txn.commit()` takes ownership
    // of `self` (it's `fn commit(mut self)`), so the borrow checker won't
    // let you accidentally use the transaction after committing.
    let mut txn = db.start_txn().await?;

    let interview_uid = uid::generate();
    let transcript_uid = uid::generate();
    let narrator_uid = uid::generate();

    // ── Phase 1: interview scaffold ──────────────────────────────────────

    tracing::info!(
        interview_uid,
        transcript_uid,
        narrator = input.narrator.clone(),
        interview_number = input.number,
        "creating new interview nodes"
    );

    if input.overwrite {
        txn.run(
            query(
                r#"
                    MATCH (p)<-[:INTERVIEWS]-(i:Interview {number: $interviewNumber})-[:HAS_TRANSCRIPT]->(t)-[:CONTAINS]->(s)
                    MATCH (i)-[:HAS_ASSET]->(a)
                    DETACH DELETE a, i, s, t, p
                "#
            ).param("interviewNumber", input.number),
        ).await?;
    }

    txn.run(
        query(
            r#"
            MERGE
                (interview:Interview
                    {
                        uid: $interviewUid,
                        number: $interviewNumber,
                        date: date($interviewDate),
                        narrator: $narratorName,
                        createdAt: datetime(),
                        updatedAt: datetime()
                    })
            MERGE (transcript:Transcript {uid: $transcriptUid})
                ON CREATE SET transcript.createdAt = datetime(), transcript.updatedAt = datetime()
                ON MATCH SET speaker.updatedAt = datetime()
            MERGE (narrator:Person {name: $narratorName, uid: $narratorUid})
                ON CREATE SET narrator.createdAt = datetime(), narrator.updatedAt = datetime()
                ON MATCH SET speaker.updatedAt = datetime()
            MERGE (interview)-[:INTERVIEWS]->(narrator)
            MERGE (interview)-[:HAS_TRANSCRIPT]->(transcript)
        "#,
        )
        .param("interviewUid", interview_uid.clone())
        .param("interviewNumber", input.number)
        .param("narratorName", input.narrator.clone())
        .param("transcriptUid", transcript_uid.clone())
        .param("narratorUid", narrator_uid.clone())
        .param("interviewDate", input.date.clone()),
    )
    .await?;

    let vimeo_id = input.assets.and_then(|a| a.vimeo_id);

    if vimeo_id.is_some() {
        tracing::debug!(vimeo_id, "seeding with Vimeo video");

        txn.run(query!(
            r#"
                MATCH (i:Interview {{uid: {interviewUid}}})
                CREATE (i)-[:HAS_ASSET]->(video:Vimeo:Asset {{vimeoId: {vid}, createdAt: datetime(), updatedAt: datetime()}})
                RETURN video
            "#,
            vid = vimeo_id.clone(),
            interviewUid = interview_uid.clone(),
        ))
        .await?;
    }

    tracing::info!(
        interview_uid,
        transcript_uid,
        narrator = input.narrator.clone(),
        "interview nodes created"
    );

    // ── Phase 2: seed statements ───────────────────────────────────────

    // Batch statements in groups of 100
    const BATCH_SIZE: usize = 500;

    let segments: Vec<TranscriptSegmentInput> = serde_json::from_str(&input.segments)?;
    let segments: Vec<TranscriptSegment> = segments
        .into_iter()
        .map(|i| TranscriptSegment {
            input: i,
            uid: uid::generate(),
        })
        .collect();

    for batch in segments.chunks(BATCH_SIZE) {
        let stmt_params: Vec<BoltType> = batch
            .iter()
            .map(|s| {
                let words_json: BoltType = if s.input.words.is_none() {
                    BoltType::Null(neo4rs::BoltNull)
                } else {
                    BoltType::from(serde_json::to_string(&s.input.words).unwrap_or_default())
                };

                let segment = &s.input;

                Ok::<BoltType, async_graphql::Error>(bolt_map(vec![
                    ("uid", BoltType::from(s.uid.clone())),
                    ("text", BoltType::from(segment.text.clone())),
                    ("startTime", BoltType::from(segment.start_time)),
                    ("endTime", BoltType::from(segment.end_time)),
                    ("speaker", BoltType::from(segment.speaker.clone())),
                    ("words", words_json),
                ]))
            })
            .collect::<Result<Vec<_>, _>>()?;

        txn.run(query!(
            r#"
                MATCH (transcript:Transcript {{uid: {transcriptUid}}})

                UNWIND {statements} AS s

                CREATE (statement:Statement {{
                    uid: s.uid,
                    text: s.text,
                    words: s.words,
                    createdAt: datetime(),
                    updatedAt: datetime()
                 }})

                CREATE (transcript)-[:CONTAINS {{
                   startTime: s.startTime,
                   endTime: s.endTime
                 }}]->(statement)

                MERGE (speaker:Speaker {{tag: coalesce(s.speaker, "UNKNOWN")}})<-[:WITH_SPEAKER]-(transcript)
                    ON CREATE SET speaker.createdAt = datetime(), speaker.updatedAt = datetime()
                    ON MATCH SET speaker.updatedAt = datetime()
                MERGE (speaker)-[:SAYS]->(statement)
            "#,
            transcriptUid = transcript_uid.clone(),
            statements = stmt_params,
        ))
        .await?;
    }

    // ── Commit ────────────────────────────────────────────────────────────
    //
    // All writes succeeded---commit the transaction. This is the only
    // point where data becomes visible to other connections. If we never
    // reach this line (early return, ?, or panic), the Txn is dropped
    // without committing and Neo4j rolls back automatically.
    tracing::info!(
        interview_uid,
        transcript_uid,
        narrator = input.narrator.clone(),
        "committing transaction..."
    );
    txn.commit().await?;
    tracing::info!(
        interview_uid,
        transcript_uid,
        narrator = input.narrator.clone(),
        "transaction successfully committed"
    );

    // ── Queue embedding ─────────────────────────────────────────────────
    //
    // The interview stands without its vectors, so a failed push is logged
    // rather than raised; the next refresh embeds it.
    let skip_embedding = match std::env::var("SKIP_SEED_EMBEDDING") {
        Ok(val) => !val.is_empty(),
        Err(_) => false,
    };
    let embeddings_queued = if skip_embedding {
        tracing::info!(
            interview_uid,
            transcript_uid,
            narrator = input.narrator.clone(),
            "skipping embeddings: SKIP_SEED_EMBEDDING envvar is set"
        );
        false
    } else {
        let job = EmbedStatements {
            scope: Scope::Interview(interview_uid.clone()),
            trigger: Trigger::Seed,
        };
        match jobs::push(ctx.data::<jobs::Queue>()?, job).await {
            Ok(()) => true,
            Err(e) => {
                tracing::error!(interview_uid, error = ?e, "failed to queue embeddings");
                false
            }
        }
    };

    // ── Build response ──────────────────────────────────────────────────

    Ok(SeedInterviewPayload {
        interview: Interview {
            uid: interview_uid,
            number: input.number,
            date: input.date.parse()?,
        },
        statement_count: segments.len() as i64,
        transcript_uid,
        embeddings_queued,
    })
}
