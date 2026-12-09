#[cfg(test)]
mod test;

use std::{io::Write, process::ExitCode};

use clap::Parser;
use entity_kind::EntityType;
use rootcause::Report;
use stream_core::StreamId;

use crate::core::{
    DEFAULT_ENTITY_ID, DEFAULT_ENTITY_TYPE, DEFAULT_STREAM_ID, StreamSummary, TargetRefusal,
};

/// Local-only CLI for piping stdin lines onto a local Redis + PostgreSQL stream.
#[derive(Debug, Parser)]
#[command(
    name = "stream_stdin",
    about = "Pipe stdin lines onto a local Redis + PostgreSQL stream"
)]
pub(crate) struct Cli {
    /// Local loopback Redis URL (redis:// or rediss://).
    /// Falls back to REDIS_URL, then DBURL, then redis://127.0.0.1:6379.
    #[arg(long, value_name = "URL")]
    pub(crate) redis_url: Option<String>,

    /// Local loopback PostgreSQL URL (postgres:// or postgresql://).
    /// Falls back to DATABASE_URL, then postgres://localhost/macrodb.
    #[arg(long, value_name = "URL")]
    pub(crate) database_url: Option<String>,

    /// Target entity type for the stream key.
    #[arg(long, default_value_t = DEFAULT_ENTITY_TYPE)]
    pub(crate) entity_type: EntityType,

    /// Target entity ID for the stream key.
    #[arg(long, default_value = DEFAULT_ENTITY_ID, value_parser = parse_entity_id)]
    pub(crate) entity_id: String,

    /// Logical stream ID within the entity.
    #[arg(long, default_value = DEFAULT_STREAM_ID, value_parser = parse_stream_id)]
    pub(crate) stream_id: String,

    /// Delete existing stream data in Redis and PostgreSQL before appending stdin lines.
    /// Requires --yes because stdin carries stream payloads.
    #[arg(long)]
    pub(crate) cleanup: bool,

    /// Approve destructive --cleanup without an interactive prompt.
    #[arg(long, requires = "cleanup")]
    pub(crate) yes: bool,

    /// Print the run summary as a single JSON document on stdout.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn needs_cleanup_approval(&self) -> bool {
        self.cleanup && !self.yes
    }

    pub(crate) fn stream_id(&self) -> StreamId {
        StreamId {
            entity_type: self.entity_type,
            entity_id: self.entity_id.clone(),
            stream_id: self.stream_id.clone(),
        }
    }
}

fn parse_entity_id(value: &str) -> Result<String, &'static str> {
    if value.is_empty()
        || value.trim() != value
        || value
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err("entity ID must be non-empty without control or surrounding whitespace");
    }

    Ok(value.to_owned())
}

fn parse_stream_id(value: &str) -> Result<String, &'static str> {
    if value.is_empty()
        || value.contains(':')
        || value.chars().any(char::is_whitespace)
        || value
            .bytes()
            .any(|byte| byte == 0 || byte.is_ascii_control())
    {
        return Err("stream ID must be non-empty without ':', whitespace, or control characters");
    }

    Ok(value.to_owned())
}

/// Process exit outcome for `stream_stdin`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    Failed,
    Refused,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Failed => Self::FAILURE,
            Outcome::Refused => Self::from(3),
        }
    }
}

pub(crate) fn write_summary(
    mut output: impl Write,
    json: bool,
    summary: &StreamSummary,
) -> Result<(), Report> {
    if json {
        serde_json::to_writer(&mut output, summary)?;
        writeln!(output)?;
    } else {
        writeln!(output, "stream: {}", summary.stream)?;
        writeln!(output, "cleaned_up: {}", summary.cleaned_up)?;
        writeln!(output, "appended_lines: {}", summary.appended_lines)?;
        writeln!(
            output,
            "skipped_empty_lines: {}",
            summary.skipped_empty_lines
        )?;
    }
    output.flush()?;
    Ok(())
}

pub(crate) fn write_refusal(
    mut diagnostics: impl Write,
    refusal: &TargetRefusal,
) -> Result<(), Report> {
    writeln!(diagnostics, "stream_stdin refused: {refusal}")?;
    diagnostics.flush()?;
    Ok(())
}

pub(crate) fn write_error(mut diagnostics: impl Write, error: &Report) -> Result<(), Report> {
    writeln!(
        diagnostics,
        "stream_stdin failed: {}",
        error.format_current_context()
    )?;
    diagnostics.flush()?;
    Ok(())
}
