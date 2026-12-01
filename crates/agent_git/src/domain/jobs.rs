//! The jobs an agent keeps in its repository, as the dashboard's index reads
//! them.
//!
//! A teammate keeps each job it hands itself as a page,
//! `.jobs/<job id>.md` on `main`, written by `@macro-inc/teammate`
//! (`behavior/capabilities/jobs/file.ts`): a YAML header with the job's
//! state, then a body with the brief and one `## Milestone|Blocker|Final ·
//! <at>` section per report. After every accepted push the service re-reads
//! the files whose blob changed and keeps one index row per job, so the
//! owner's dashboard reads Postgres, never the repository. Only the fields
//! the index shows are parsed; the rest of the file is the agent's.

use chrono::{DateTime, Utc};
use serde::Deserialize;

/// Where the jobs live in the repository, on `main`.
pub const JOBS_DIRECTORY: &str = ".jobs";

/// What a job file's name ends with.
pub const JOB_FILE_SUFFIX: &str = ".md";

/// The job file format this index reads.
const DIGEST_VERSION: u8 = 2;

/// A digest file on `main`: its job id (the file's stem) and git blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestFile {
    /// The job's id, from the file name.
    pub job_id: String,
    /// The file's git blob id.
    pub blob_sha: String,
}

/// The digests on `main` at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigestListing {
    /// The commit `main` pointed at.
    pub commit_sha: String,
    /// Every digest file there.
    pub files: Vec<DigestFile>,
}

/// A job's state, as its digest says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum JobStatus {
    /// Waiting its turn.
    Queued,
    /// Its run holds the teammate's one slot.
    Running,
    /// Waiting on a person's answer.
    Blocked,
    /// Finished.
    Done,
    /// Ended without finishing.
    Failed,
    /// Called off.
    Cancelled,
}

/// A report's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, strum::AsRefStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum ReportKind {
    /// Progress worth knowing.
    Milestone,
    /// Something only a person can get it past.
    Blocker,
    /// The job's final word.
    Final,
}

#[derive(Deserialize)]
struct Report {
    kind: ReportKind,
    at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct Blocker {
    text: String,
}

/// A job file's header, as far as the index reads it (snake_case, as
/// `file.ts` writes it).
#[derive(Deserialize)]
struct Header {
    version: u8,
    id: String,
    label: String,
    status: JobStatus,
    queued_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    macro_task_id: Option<String>,
    cost_usd: Option<f64>,
    blocker: Option<Blocker>,
    #[serde(default)]
    reports: Vec<Report>,
}

/// The YAML header and the body of a job file, or `None` with no header.
fn split(text: &str) -> Option<(&str, &str)> {
    let rest = text
        .strip_prefix("---\r\n")
        .or_else(|| text.strip_prefix("---\n"))?;
    let mut at = 0;
    loop {
        let end = rest[at..].find('\n').map(|offset| at + offset);
        let line = &rest[at..end.unwrap_or(rest.len())];
        if line.trim_end_matches('\r') == "---" {
            return Some((&rest[..at], end.map_or("", |end| &rest[end + 1..])));
        }
        at = end? + 1;
    }
}

/// A report heading's kind, time and outcome, if the line is one (and not an escaped one).
fn report_heading(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("## ")?;
    let (kind, rest) = rest.split_once(" · ")?;
    if !matches!(kind, "Milestone" | "Blocker" | "Final") {
        return None;
    }
    Some(rest)
}

/// Whether a line, with any `\` taken off its front, is a report heading.
fn looks_like_heading(line: &str) -> bool {
    report_heading(line.trim_start_matches('\\')).is_some()
}

/// The text of each report section in the body, in order, as `file.ts`
/// writes them: from the blank line after the heading to the blank line
/// before the next one, with one escape taken off lines that look like a
/// heading.
fn report_texts(body: &str) -> Vec<String> {
    let body = body.strip_suffix('\n').unwrap_or(body);
    let lines: Vec<&str> = body.split('\n').collect();
    let starts: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| report_heading(line).is_some())
        .map(|(index, _)| index)
        .collect();
    starts
        .iter()
        .enumerate()
        .map(|(index, start)| {
            let to = starts.get(index + 1).copied().unwrap_or(lines.len());
            let mut part = &lines[start + 1..to];
            if part.first() == Some(&"") {
                part = &part[1..];
            }
            if to < lines.len() && part.last() == Some(&"") {
                part = &part[..part.len() - 1];
            }
            part.iter()
                .map(|line| match line.strip_prefix('\\') {
                    Some(rest) if looks_like_heading(line) => rest,
                    _ => line,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

/// One job's index row.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedJob {
    /// The job's id.
    pub job_id: String,
    /// The digest's git blob.
    pub blob_sha: String,
    /// The commit it was read at.
    pub commit_sha: String,
    /// A few words naming it.
    pub label: String,
    /// Where it is.
    pub status: JobStatus,
    /// What it waits on, while blocked.
    pub blocker_text: Option<String>,
    /// Its latest report.
    pub last_report: Option<LastReport>,
    /// The Macro task that tracks it.
    pub macro_task_id: Option<String>,
    /// What its runs cost so far.
    pub cost_usd: Option<f64>,
    /// Its place in the queue.
    pub queued_at: DateTime<Utc>,
    /// When the digest last changed.
    pub updated_at: DateTime<Utc>,
}

/// A job's latest report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastReport {
    /// What kind it was.
    pub kind: ReportKind,
    /// What it said: the line already posted to the conversation.
    pub text: String,
    /// When.
    pub at: DateTime<Utc>,
}

/// Why a job file was not indexed.
#[derive(Debug, thiserror::Error)]
pub enum DigestError {
    /// No YAML header at the top.
    #[error("not a job file: no header")]
    NoHeader,
    /// Not UTF-8.
    #[error("not a job file: not UTF-8")]
    NotText,
    /// A header that isn't YAML, or isn't a job's.
    #[error("not a job file: {0}")]
    Malformed(#[from] serde_yaml::Error),
    /// A format this index doesn't know.
    #[error("unknown job file version {0}")]
    UnknownVersion(u8),
    /// The id inside isn't the file's name.
    #[error("job id doesn't match its file")]
    IdMismatch,
    /// The body's report sections aren't the header's reports.
    #[error("the body's report sections don't match the header")]
    SectionsMismatch,
}

/// The longest text kept from a report or blocker: the dashboard shows a line.
const TEXT_LIMIT: usize = 2_000;

fn clipped(text: String) -> String {
    match text.char_indices().nth(TEXT_LIMIT) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

/// The index row for a job file's contents.
pub fn index_row(
    file: &DigestFile,
    commit_sha: &str,
    contents: &[u8],
) -> Result<IndexedJob, DigestError> {
    let text = std::str::from_utf8(contents).map_err(|_| DigestError::NotText)?;
    let (header, body) = split(text).ok_or(DigestError::NoHeader)?;
    let header: Header = serde_yaml::from_str(header)?;
    if header.version != DIGEST_VERSION {
        return Err(DigestError::UnknownVersion(header.version));
    }
    if header.id != file.job_id {
        return Err(DigestError::IdMismatch);
    }
    let texts = report_texts(body);
    if texts.len() != header.reports.len() {
        return Err(DigestError::SectionsMismatch);
    }
    let last_report = header
        .reports
        .into_iter()
        .zip(texts)
        .max_by_key(|(report, _)| report.at)
        .map(|(report, text)| LastReport {
            kind: report.kind,
            text: clipped(text),
            at: report.at,
        });
    Ok(IndexedJob {
        job_id: header.id,
        blob_sha: file.blob_sha.clone(),
        commit_sha: commit_sha.to_owned(),
        label: clipped(header.label),
        status: header.status,
        blocker_text: header.blocker.map(|blocker| clipped(blocker.text)),
        last_report,
        macro_task_id: header.macro_task_id,
        cost_usd: header
            .cost_usd
            .filter(|cost| cost.is_finite() && *cost >= 0.0),
        queued_at: header.queued_at,
        updated_at: header.updated_at,
    })
}

/// A job id that can name a file: the teammate refuses any other.
pub fn is_job_id(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

/// What one indexing pass did.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct IndexOutcome {
    /// Digests read and written to the index.
    pub changed: usize,
    /// Digests that didn't parse, left out.
    pub invalid: usize,
    /// Rows whose digest is gone from `main`.
    pub removed: usize,
}

#[cfg(test)]
mod test;
