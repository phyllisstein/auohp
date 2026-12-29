use super::error::RpcError;

use crate::jobs::{self, EmbedStatements, Queue, Scope, Trigger};

use anyhow::Result;
use axum::extract::{Json, State};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Arguments {
    pub scope: Scope,
    pub trigger: Trigger,
}

#[axum::debug_handler]
pub async fn enqueue_embedding_job(
    State(queue): State<Queue>,
    Json(args): Json<Arguments>,
) -> Result<(), RpcError> {
    let job = EmbedStatements {
        scope: args.scope,
        trigger: args.trigger,
    };
    jobs::push(&queue, job).await?;
    Ok(())
}
