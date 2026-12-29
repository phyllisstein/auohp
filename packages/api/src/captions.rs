//! Caption generation --- transport-agnostic//!
//! Produces WebVTT text for an interview's statements. Both the GraphQL
//! `captions` resolver and the REST `/interview/{n}/captions` endpoint call
//! `generate_vtt`; neither transport's types appear here. The function takes a
//! `&Db` and returns a plain `String`, so it depends on the graph and nothing
//! about how the result is served. Dependency points inward: transports depend
//! on this module, never the reverse.

use crate::graphql::nodes::StatementNode;
use crate::neo4j::Db;
use anyhow::Result;
use jiff::{Span, SpanRound, ToSpan, Unit, fmt::friendly::SpanPrinter};
use neo4rs::query;

// FIXME: reaching up into `graphql::nodes` for `StatementNode` is the wrong
// direction --- a transport-agnostic module should not depend on the GraphQL
// layer. This is the coupling `nodes.rs` already flags: it exists only because
// the node projections are still mis-homed under `graphql/`. Extracting captions
// is what surfaces the pressure to lift those projections into `auohp-core`,
// where both this module and the GraphQL layer could depend on them cleanly.

static PRINTER: SpanPrinter = SpanPrinter::new()
    .hours_minutes_seconds(true)
    .precision(Some(3));
const ZEROED_TIMESTAMP: &str = "00:00:00.000";

fn format_millisecond_timestamp(t: i64) -> Result<String> {
    let span = t.milliseconds().round(
        SpanRound::new()
            .largest(Unit::Hour)
            .smallest(Unit::Millisecond),
    )?;

    Ok(PRINTER.span_to_string(&span))
}

/// Build a WebVTT document for an interview's statements, ordered by start time.
pub async fn generate_vtt(db: &Db, interview_number: i64) -> Result<String> {
    let mut statement_stream = db
        .execute(query!(
            "
            MATCH
                (int:Interview {{number: {number}}})-[:HAS_TRANSCRIPT]->
                (:Transcript)-[meta:CONTAINS]->
                (statement:Statement)
            RETURN statement, meta.startTime as startTime, meta.endTime as endTime
            ORDER BY meta.startTime ASCENDING
        ",
            number = interview_number,
        ))
        .await?;

    let mut vtts: Vec<String> = vec!["WEBVTT\n".into()];

    while let Some(row) = statement_stream.next().await? {
        let statement: neo4rs::Node = row.get("statement")?;
        let sn: StatementNode = statement.to()?;

        let start_time: neo4rs::BoltFloat = row.get("startTime")?;
        let end_time: neo4rs::BoltFloat = row.get("endTime")?;

        let start_timestamp = format_millisecond_timestamp((start_time.value * 1_000.0) as i64)?;
        let end_timestamp = format_millisecond_timestamp((end_time.value * 1_000.0 - 1.0) as i64)?;

        let text = sn.text.clone();

        vtts.push(format!(
            "{suid}\n{start_timestamp} --> {end_timestamp}\n{text}\n",
            suid = sn.uid
        ))
    }

    Ok(vtts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use asserting::prelude::*;
    use rand::RngExt;
    use rand::rngs::ThreadRng;

    #[test]
    fn creates_valid_timestamp_from_fractional_seconds() {
        const MS: i64 = 1_7947;
        const STAMP: &str = "00:00:17.947";

        let as_str = format_millisecond_timestamp(MS).unwrap();
        println!("ms: {MS}");
        println!("timestamp: {as_str}");

        assert_that!(as_str).is_equal_to(STAMP);
    }

    #[test]
    fn creates_valid_timestamp_from_round_seconds() {
        const MS: i64 = 1_500;
        const STAMP: &str = "00:00:01.500";

        let as_str = format_millisecond_timestamp(MS).unwrap();
        println!("ms: {MS}");
        println!("timestamp: {as_str}");

        assert_that!(as_str).is_equal_to(STAMP);
    }

    #[test]
    fn pads_contiguous_timestamps() {
        let base_r: i64 = rand::rng().random_range(500..=5_000);

        let t1 = base_r + 500;
        let t2 = base_r - 500;
        let ts_1 = format_millisecond_timestamp(t1).unwrap();
        let ts_2 = format_millisecond_timestamp(t2).unwrap();

        println!("t1:\t\t{t1}");
        println!("t2:\t\t{t2}");
        println!("ts_1:\t{ts_1}");
        println!("ts_2:\t{ts_2}");

        assert_that!(ts_1).is_not_equal_to(ts_2);
    }
}
