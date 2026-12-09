#[cfg(test)]
mod test;

use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, ValueEnum, builder::TypedValueParser as _};
use documents_core::released_attachments::QUEUE_DEPTH_CAP;
use documents_core::released_attachments::orphans::{
    DEFAULT_MAX_QUEUE_DEPTH, DEFAULT_PAGE_SIZE, DEFAULT_PER_SECOND, MAX_PAGE_SIZE, ScanOptions,
    ScanProgress,
};
use macro_env::Environment;

use super::outbound::{QUEUE, check_process_overrides};

/// Queue email attachment documents whose mail went before the released-attachment queue existed.
#[derive(Debug, Parser)]
#[command(version, about)]
pub(super) struct Cli {
    /// Deployment to target.
    #[arg(long, value_enum)]
    pub(super) env: Deployment,

    /// Queue the orphans for the drain. Omit for a dry run.
    #[arg(long)]
    pub(super) apply: bool,

    /// Approve an apply without an interactive prompt.
    #[arg(long)]
    pub(super) yes: bool,

    /// Write one JSON summary to stdout.
    #[arg(long)]
    pub(super) json: bool,

    /// JSON checkpoint file, dedicated to one deployment and scan mode.
    #[arg(long, value_parser = clap::builder::OsStringValueParser::new().try_map(state_path))]
    pub(super) state_file: PathBuf,

    /// Start after this entity ID with fresh counts, replacing the saved cursor.
    #[arg(long, value_parser = parse_cursor)]
    pub(super) after: Option<String>,

    /// Property rows read per page, at most 2,000.
    #[arg(long, default_value_t = DEFAULT_PAGE_SIZE, value_parser = parse_page_size)]
    page_size: NonZeroU32,

    /// Most orphans queued per second.
    #[arg(long, default_value_t = DEFAULT_PER_SECOND)]
    per_second: NonZeroU32,

    /// Wait while more documents than this wait in the queue.
    #[arg(long, default_value_t = DEFAULT_MAX_QUEUE_DEPTH, value_parser = parse_queue_depth)]
    max_queue_depth: u32,
}

impl Cli {
    pub(super) fn options(&self) -> ScanOptions {
        ScanOptions {
            page_size: self.page_size,
            per_second: self.per_second,
            max_queue_depth: self.max_queue_depth,
        }
    }

    pub(super) fn preflight(
        &self,
        stdin_is_tty: bool,
        stderr_is_tty: bool,
        env_keys: impl IntoIterator<Item = OsString>,
    ) -> anyhow::Result<()> {
        check_process_overrides(env_keys)?;
        anyhow::ensure!(
            !self.apply || self.yes || (stdin_is_tty && stderr_is_tty),
            "--apply requires a terminal on stdin and stderr or --yes"
        );
        Ok(())
    }
}

fn state_path(value: OsString) -> Result<PathBuf, &'static str> {
    let path = PathBuf::from(value);
    if path == Path::new("-")
        || path.file_name().is_none()
        || path.as_os_str().as_encoded_bytes().contains(&0)
        || path.as_os_str().as_encoded_bytes().ends_with(b"/")
        || path.as_os_str().as_encoded_bytes().ends_with(b"/.")
        || path.as_os_str().as_encoded_bytes().ends_with(b".lock")
    {
        return Err("expected a state file path");
    }
    Ok(path)
}

fn parse_cursor(value: &str) -> Result<String, &'static str> {
    // This cursor ranges over entity_properties.entity_id, a text key shared
    // by multiple entity types.
    if value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err("expected a nonempty entity ID without control characters");
    }
    Ok(value.to_owned())
}

fn parse_page_size(value: &str) -> Result<NonZeroU32, String> {
    value
        .parse::<NonZeroU32>()
        .ok()
        .filter(|size| size.get() <= MAX_PAGE_SIZE)
        .ok_or_else(|| format!("expected a page size between 1 and {MAX_PAGE_SIZE}"))
}

fn parse_queue_depth(value: &str) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|depth| i64::from(*depth) < QUEUE_DEPTH_CAP)
        .ok_or_else(|| {
            format!(
                "expected a queue depth from 0 through {}",
                QUEUE_DEPTH_CAP - 1
            )
        })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(super) enum Deployment {
    Dev,
    Prod,
}

impl From<Deployment> for Environment {
    fn from(deployment: Deployment) -> Self {
        match deployment {
            Deployment::Dev => Self::Develop,
            Deployment::Prod => Self::Production,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Outcome {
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

pub(super) fn confirm(
    mut input: impl BufRead,
    mut stderr: impl Write,
    environment: Environment,
    host: &str,
) -> bool {
    let expected = match environment {
        Environment::Production => "prod enqueue orphans",
        Environment::Develop => "y",
        Environment::Local => return false,
    };
    let prompt = write_apply_target(&mut stderr, environment, host)
        .and_then(|()| writeln!(stderr, "Type '{expected}' to continue:"))
        .and_then(|()| stderr.flush());

    let mut answer = String::new();
    prompt.is_ok()
        && input.read_line(&mut answer).is_ok_and(|bytes| bytes > 0)
        && answer.ends_with('\n')
        && answer.trim_end_matches(['\r', '\n']) == expected
}

pub(super) fn write_apply_target(
    mut stderr: impl Write,
    environment: Environment,
    host: &str,
) -> std::io::Result<()> {
    writeln!(
        stderr,
        "Queue orphaned email attachments in {environment} at {host}/macrodb, table {QUEUE}. The drain moves unadopted attachments to Trash."
    )
}

pub(super) fn mode(apply: bool) -> &'static str {
    if apply { "--apply" } else { "dry-run" }
}

pub(super) fn write_summary(
    mut stdout: impl Write,
    progress: &ScanProgress,
    json: bool,
) -> anyhow::Result<()> {
    if json {
        serde_json::to_writer(&mut stdout, progress)?;
        writeln!(stdout)?;
        return Ok(());
    }

    let counts = &progress.counts;
    writeln!(
        stdout,
        "Orphaned email attachment scan ({})",
        mode(progress.apply)
    )?;
    writeln!(
        stdout,
        "  after: {:?}",
        progress.after.as_deref().unwrap_or("")
    )?;
    writeln!(stdout, "  pages: {}", progress.pages)?;
    writeln!(stdout, "  finished: {}", progress.finished)?;
    writeln!(
        stdout,
        "  source_not_from_import: {}",
        counts.source_not_from_import
    )?;
    writeln!(stdout, "  orphans: {}", counts.orphans)?;
    writeln!(stdout, "    mailbox_gone: {}", counts.mailbox_gone)?;
    writeln!(
        stdout,
        "    mailbox_recreated: {}",
        counts.mailbox_recreated
    )?;
    writeln!(stdout, "    thread_gone: {}", counts.thread_gone)?;
    writeln!(stdout, "    message_gone: {}", counts.message_gone)?;
    writeln!(
        stdout,
        "    attachment_replaced: {}",
        counts.attachment_replaced
    )?;
    if progress.apply {
        writeln!(stdout, "  enqueued: {}", counts.enqueued)?;
        writeln!(stdout, "  already_queued: {}", counts.already_queued)?;
    } else {
        writeln!(stdout, "  would_trash: {}", counts.would_trash)?;
        writeln!(
            stdout,
            "  would_keep_adopted: {}",
            counts.would_keep_adopted
        )?;
        writeln!(
            stdout,
            "  would_keep_in_trash: {}",
            counts.would_keep_in_trash
        )?;
        writeln!(stdout, "  would_skip: {}", counts.would_skip)?;
    }
    Ok(())
}
