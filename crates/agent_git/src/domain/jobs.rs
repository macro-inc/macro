//! The jobs an agent keeps in its repository, as the dashboard's index reads
//! them.
//!
//! A teammate keeps each job it hands itself as a digest file,
//! `state/jobs/<job id>.json` on `main`, written by `@macro-inc/teammate`
//! (`behavior/capabilities/jobs/digest.ts`). After every accepted push the
//! service re-reads the digests whose blob changed and keeps one index row
//! per job, so the owner's dashboard reads Postgres, never the repository.
//! Only the fields the index shows are parsed; the rest of the file is the
//! agent's.

use chrono::{DateTime, Utc};
use serde::Deserialize;

/// Where the digests live in the repository, on `main`.
pub const JOBS_DIRECTORY: &str = "state/jobs";

/// The digest format this index reads.
const DIGEST_VERSION: u8 = 1;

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
#[serde(rename_all = "camelCase")]
struct Report {
    kind: ReportKind,
    text: String,
    at: DateTime<Utc>,
}

#[derive(Deserialize)]
struct Blocker {
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Digest {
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

/// Why a digest was not indexed.
#[derive(Debug, thiserror::Error)]
pub enum DigestError {
    /// Not JSON, or not a digest.
    #[error("not a job digest: {0}")]
    Malformed(#[from] serde_json::Error),
    /// A format this index doesn't know.
    #[error("unknown digest version {0}")]
    UnknownVersion(u8),
    /// The id inside isn't the file's name.
    #[error("digest id doesn't match its file")]
    IdMismatch,
}

/// The longest text kept from a report or blocker: the dashboard shows a line.
const TEXT_LIMIT: usize = 2_000;

fn clipped(text: String) -> String {
    match text.char_indices().nth(TEXT_LIMIT) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

/// The index row for a digest file's contents.
pub fn index_row(
    file: &DigestFile,
    commit_sha: &str,
    contents: &[u8],
) -> Result<IndexedJob, DigestError> {
    let digest: Digest = serde_json::from_slice(contents)?;
    if digest.version != DIGEST_VERSION {
        return Err(DigestError::UnknownVersion(digest.version));
    }
    if digest.id != file.job_id {
        return Err(DigestError::IdMismatch);
    }
    let last_report = digest
        .reports
        .into_iter()
        .max_by_key(|report| report.at)
        .map(|report| LastReport {
            kind: report.kind,
            text: clipped(report.text),
            at: report.at,
        });
    Ok(IndexedJob {
        job_id: digest.id,
        blob_sha: file.blob_sha.clone(),
        commit_sha: commit_sha.to_owned(),
        label: clipped(digest.label),
        status: digest.status,
        blocker_text: digest.blocker.map(|blocker| clipped(blocker.text)),
        last_report,
        macro_task_id: digest.macro_task_id,
        cost_usd: digest
            .cost_usd
            .filter(|cost| cost.is_finite() && *cost >= 0.0),
        queued_at: digest.queued_at,
        updated_at: digest.updated_at,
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
