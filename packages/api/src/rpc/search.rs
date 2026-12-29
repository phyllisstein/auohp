use crate::neo4j::Db;

use anyhow::Result;
use axum::extract::{Json, State};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Arguments {
    pub query: String,
}
