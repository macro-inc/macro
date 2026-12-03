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
const JOB_FILE_VERSION: u8 = 2;

/// A job file on `main`: its job id (the file's stem) and git blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobFile {
    /// The job's id, from the file name.
    pub job_id: String,
    /// The file's git blob id.
    pub blob_sha: String,
}

/// The job files on `main` at one commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobListing {
    /// The commit `main` pointed at.
    pub commit_sha: String,
    /// Every job file there.
    pub files: Vec<JobFile>,
}

/// A job's state, as its file says.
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
    /// Waiting for its payer's AI credits to come back, in its place.
    Paused,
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

impl ReportKind {
    /// The word its section heading starts with.
    fn heading(self) -> &'static str {
        match self {
            Self::Milestone => "Milestone",
            Self::Blocker => "Blocker",
            Self::Final => "Final",
        }
    }
}

#[derive(Deserialize)]
struct Report {
    kind: ReportKind,
    at: String,
    outcome: Option<String>,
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

/// A report section's heading, as `file.ts` writes it: `## Milestone · <at>`,
/// `## Blocker · <at>` or `## Final · <at> · <outcome>`.
struct Heading<'a> {
    kind: &'a str,
    at: &'a str,
    outcome: Option<&'a str>,
}

/// The heading a line is, with the `\` escapes in front of it (none for a
/// real heading), by the exact pattern `file.ts` writes and escapes.
fn heading(line: &str) -> Option<(&str, Heading<'_>)> {
    let (_, escapes, kind, at, outcome) = lazy_regex::regex_captures!(
        r"^(\\*)## (Milestone|Blocker|Final) · (\S+)(?: · (\S+))?$",
        line
    )?;
    Some((
        escapes,
        Heading {
            kind,
            at,
            outcome: (!outcome.is_empty()).then_some(outcome),
        },
    ))
}

/// Each report section in the body, in order, with its text as `file.ts`
/// writes it: from the blank line after the heading to the blank line before
/// the next one, with one escape taken off lines that look like a heading.
fn report_sections(body: &str) -> Vec<(Heading<'_>, String)> {
    let body = body.strip_suffix('\n').unwrap_or(body);
    let lines: Vec<&str> = body.split('\n').collect();
    let starts: Vec<(usize, Heading<'_>)> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| match heading(line) {
            Some(("", found)) => Some((index, found)),
            _ => None,
        })
        .collect();
    let ends: Vec<usize> = starts
        .iter()
        .skip(1)
        .map(|(index, _)| *index)
        .chain(std::iter::once(lines.len()))
        .collect();
    starts
        .into_iter()
        .zip(ends)
        .map(|((start, found), to)| {
            let mut part = &lines[start + 1..to];
            if part.first() == Some(&"") {
                part = &part[1..];
            }
            if to < lines.len() && part.last() == Some(&"") {
                part = &part[..part.len() - 1];
            }
            let text = part
                .iter()
                .map(|line| match heading(line) {
                    Some((escapes, _)) if !escapes.is_empty() => &line[1..],
                    _ => line,
                })
                .collect::<Vec<_>>()
                .join("\n");
            (found, text)
        })
        .collect()
}

/// One job's index row.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexedJob {
    /// The job's id.
    pub job_id: String,
    /// The job file's git blob.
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
    /// When the job last changed.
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
pub enum JobFileError {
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
    file: &JobFile,
    commit_sha: &str,
    contents: &[u8],
) -> Result<IndexedJob, JobFileError> {
    let text = std::str::from_utf8(contents).map_err(|_| JobFileError::NotText)?;
    let (header, body) = split(text).ok_or(JobFileError::NoHeader)?;
    let header: Header = serde_yaml::from_str(header)?;
    if header.version != JOB_FILE_VERSION {
        return Err(JobFileError::UnknownVersion(header.version));
    }
    if header.id != file.job_id {
        return Err(JobFileError::IdMismatch);
    }
    let sections = report_sections(body);
    let matches = sections.len() == header.reports.len()
        && header
            .reports
            .iter()
            .zip(&sections)
            .all(|(report, (found, _))| {
                found.kind == report.kind.heading()
                    && found.at == report.at
                    && found.outcome == report.outcome.as_deref()
            });
    if !matches {
        return Err(JobFileError::SectionsMismatch);
    }
    let last_report = header
        .reports
        .into_iter()
        .zip(sections)
        .map(|(report, (_, text))| {
            let at = DateTime::parse_from_rfc3339(&report.at)
                .map_err(|_| JobFileError::SectionsMismatch)?
                .with_timezone(&Utc);
            Ok::<_, JobFileError>(LastReport {
                kind: report.kind,
                text: clipped(text),
                at,
            })
        })
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .max_by_key(|report| report.at);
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
    /// Job files read and written to the index.
    pub changed: usize,
    /// Job files that didn't parse, left out.
    pub invalid: usize,
    /// Rows whose job file is gone from `main`.
    pub removed: usize,
}

#[cfg(test)]
mod test;
