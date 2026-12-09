#[cfg(test)]
mod test;

use std::{
    ffi::OsString,
    io::Write,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

use agent_session_core::model::{AgentSessionId, AgentSessionLog};
use bot_id::{BotId, MACRO_CODER_BOT_ID};
use clap::{
    Parser,
    builder::{OsStringValueParser, TypedValueParser as _},
};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;

use crate::core::{
    NonEmptySlug, Progress, RepoUrl, SeedError, SeedRequest, SeedSummary, SessionSeeder,
    WorkspacePath, seed_entries,
};

pub(crate) const DEFAULT_OWNER: &str = "macro|dev@example.com";
pub(crate) const DEFAULT_MODEL: &str = "claude-opus-5";
pub(crate) const DEFAULT_HARNESS: &str = "claude-code";
pub(crate) const DEFAULT_REPO_URL: &str = "https://github.com/macro/cloud-storage";
pub(crate) const DEFAULT_WORKSPACE: &str = "/workspace";

/// Seed a fresh agent session into a local loopback Postgres database from a
/// recorded JSONL session.
#[derive(Debug, Parser)]
#[command(about = "Seed an agent session into local Postgres from a recorded JSONL session")]
pub(crate) struct Cli {
    /// Path to a session recording, e.g. ~/.agent_runtime_sessions/<id>.jsonl.
    #[arg(value_parser = OsStringValueParser::new().try_map(parse_recording_path))]
    pub(crate) recording: PathBuf,

    /// Local loopback PostgreSQL URL. Defaults to DATABASE_URL when set, or
    /// postgres://user:password@localhost:5432/macrodb. Non-loopback hosts and
    /// ambient PG* overrides are refused with exit code 3.
    #[arg(short, long)]
    pub(crate) database_url: Option<String>,

    /// Macro user who owns the seeded session.
    #[arg(long, default_value = DEFAULT_OWNER, value_parser = parse_owner)]
    pub(crate) owner: MacroUserIdStr<'static>,

    /// Bot UUID the session runs as.
    #[arg(long, default_value_t = MACRO_CODER_BOT_ID)]
    pub(crate) bot_id: BotId,

    /// Model slug recorded on the session.
    #[arg(long, default_value = DEFAULT_MODEL)]
    pub(crate) model: NonEmptySlug,

    /// Harness slug recorded on the session.
    #[arg(long, default_value = DEFAULT_HARNESS)]
    pub(crate) harness: NonEmptySlug,

    /// Repository URL the session is nominally working in.
    #[arg(long, default_value = DEFAULT_REPO_URL)]
    pub(crate) repo_url: RepoUrl,

    /// Absolute workspace directory the session's harness nominally ran in.
    #[arg(long, default_value = DEFAULT_WORKSPACE)]
    pub(crate) workspace: WorkspacePath,

    /// Print the seeding summary as a single JSON document on stdout.
    #[arg(long)]
    pub(crate) json: bool,
}

impl Cli {
    pub(crate) fn seed_request(&self) -> SeedRequest {
        SeedRequest {
            owner: self.owner.clone(),
            bot_id: self.bot_id,
            model: self.model.clone(),
            harness: self.harness.clone(),
            repo_url: self.repo_url.clone(),
            workspace: self.workspace.clone(),
        }
    }
}

fn parse_recording_path(value: OsString) -> Result<PathBuf, &'static str> {
    let bytes = value.as_encoded_bytes();
    if bytes.is_empty() {
        return Err("recording path must not be empty");
    }
    if bytes.contains(&0) {
        return Err("recording path must not contain NUL bytes");
    }
    Ok(PathBuf::from(value))
}

fn parse_owner(value: &str) -> Result<MacroUserIdStr<'static>, &'static str> {
    MacroUserIdStr::try_from(value.to_owned())
        .map_err(|_| "expected a Macro user ID (for example macro|dev@example.com)")
}

/// Write a progress milestone to stderr/diagnostics.
pub(crate) fn write_progress(mut diagnostics: impl Write, progress: Progress, elapsed: Duration) {
    let _ = writeln!(
        diagnostics,
        "  {} / {} frames ({elapsed:.1?})",
        progress.written, progress.total
    );
}

/// Write the final seeding summary strictly to stdout.
pub(crate) fn write_summary(
    mut output: impl Write,
    json: bool,
    summary: &SeedSummary,
) -> Result<(), Report> {
    if json {
        serde_json::to_writer(&mut output, summary)?;
        writeln!(output)?;
    } else {
        writeln!(output, "session:  {}", summary.session_id)?;
        writeln!(output, "entries:  {}", summary.entries)?;
    }
    output.flush()?;
    Ok(())
}

/// Persist parsed entries through `seeder`, writing progress strictly to
/// `stderr` and the final summary strictly to `stdout`.
pub(crate) async fn seed_parsed_entries(
    session_id: AgentSessionId,
    request: &SeedRequest,
    entries: Vec<AgentSessionLog>,
    seeder: &mut impl SessionSeeder,
    json: bool,
    stdout: impl Write,
    mut stderr: impl Write,
) -> Result<SeedSummary, Report> {
    let started = Instant::now();
    let summary = seed_entries(session_id, request, entries, seeder, |progress| {
        write_progress(&mut stderr, progress, started.elapsed());
    })
    .await
    .map_err(format_seed_error)?;
    write_summary(stdout, json, &summary)?;
    Ok(summary)
}

pub(crate) fn format_seed_error(error: SeedError) -> Report {
    let mut message = error.to_string();
    let mut cause = std::error::Error::source(&error);
    while let Some(source) = cause {
        message.push_str(": ");
        message.push_str(&source.to_string());
        cause = source.source();
    }
    rootcause::report!("{message}")
}

/// Process exit status mapped exhaustively to documented exit codes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Recording seeded successfully.
    Success,
    /// Operational failure (I/O, parse, database, or serialization error).
    Failed,
    /// Target safety refusal (non-loopback database URL or ambient override).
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
