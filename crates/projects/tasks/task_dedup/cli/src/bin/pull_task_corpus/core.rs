use std::num::NonZeroUsize;

use anyhow::Result;
use futures::StreamExt as _;
use task_dedup_core::eval::{CorpusTask, TaskSource};

#[cfg(test)]
mod test;

pub(super) struct CandidateRow {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) owner: String,
    pub(super) properties: serde_json::Value,
}

pub(super) trait BodySource {
    async fn task_body(&self, id: &str) -> Result<String>;
}

pub(super) trait SensitivityScreen {
    async fn is_sensitive(&self, title: &str, body: &str) -> bool;
}

pub(super) async fn pull_explicit(
    source: &impl BodySource,
    rows: Vec<CandidateRow>,
    concurrency: NonZeroUsize,
) -> Vec<CorpusTask> {
    futures::stream::iter(rows)
        .map(|row| async move {
            let body = source.task_body(&row.id).await.unwrap_or_default();
            into_corpus_task(row, body.trim())
        })
        .buffer_unordered(concurrency.get())
        .collect()
        .await
}

#[derive(Default)]
pub(super) struct ScreenedTasks {
    pub(super) title_only: Vec<CorpusTask>,
    pub(super) with_body: Vec<CorpusTask>,
    pub(super) dropped: usize,
}

pub(super) async fn pull_screened(
    source: &impl BodySource,
    screen: &impl SensitivityScreen,
    rows: Vec<CandidateRow>,
    limit_per_set: usize,
    concurrency: NonZeroUsize,
) -> ScreenedTasks {
    let mut results = futures::stream::iter(rows)
        .map(|row| async move {
            let body = source.task_body(&row.id).await.ok()?;
            let body = body.trim();
            if screen.is_sensitive(&row.title, body).await {
                return None;
            }
            Some(into_corpus_task(row, body))
        })
        .buffer_unordered(concurrency.get());

    let mut report = ScreenedTasks::default();
    while let Some(result) = results.next().await {
        let Some(task) = result else {
            report.dropped += 1;
            continue;
        };
        let set = if task.body.is_empty() {
            &mut report.title_only
        } else {
            &mut report.with_body
        };
        if set.len() < limit_per_set {
            set.push(task);
        }
    }
    report
}

fn into_corpus_task(row: CandidateRow, body: &str) -> CorpusTask {
    CorpusTask {
        id: row.id,
        title: anonymize(&row.title),
        body: anonymize(body),
        owner: Some(anonymize(&row.owner)),
        source: TaskSource::Prod,
        properties: Some(anonymize_properties(&row.properties))
            .filter(|value| !is_empty_json_array(value)),
    }
}

/// Fictitious names used to anonymize employee emails. Real owner/assignee
/// emails are mapped deterministically onto `macro|<name>@macro.com`.
const FAKE_NAMES: [&str; 20] = [
    "alex.rivera",
    "sam.chen",
    "jordan.blake",
    "taylor.morgan",
    "casey.nguyen",
    "riley.patel",
    "quinn.foster",
    "avery.diaz",
    "morgan.reed",
    "drew.kim",
    "jamie.ortiz",
    "reese.walsh",
    "parker.hayes",
    "skyler.brooks",
    "rowan.cole",
    "emerson.gray",
    "hayden.ross",
    "logan.pierce",
    "sasha.bennett",
    "micah.stone",
];

/// Deterministic FNV-1a hash, used to map a real email's local part onto one of
/// the fixed fake names stably across runs.
fn fnv1a(text: &str) -> u64 {
    let mut hash = 1469598103934665603_u64;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(1099511628211);
    }
    hash
}

/// Maps one real `…@macro.com` token to a fictitious one, preserving a leading
/// `macro|` prefix when present. The mapping is stable per local part.
fn fake_for(token: &str) -> String {
    let (prefix, rest) = match token.strip_prefix("macro|") {
        Some(rest) => ("macro|", rest),
        None => ("", token),
    };
    let local = rest.split('@').next().unwrap_or(rest);
    let name = FAKE_NAMES[(fnv1a(local) % FAKE_NAMES.len() as u64) as usize];
    format!("{prefix}{name}@macro.com")
}

/// Collects every `…@macro.com` email token in `text`, including a leading
/// `macro|` prefix when present, longest first so replacements don't clobber
/// each other (the prefixed form is replaced before its bare substring).
fn collect_macro_emails(text: &str) -> Vec<String> {
    const DOMAIN: &str = "@macro.com";
    let is_local = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-');

    let mut tokens = Vec::new();
    let mut search_from = 0;
    while let Some(rel) = text[search_from..].find(DOMAIN) {
        let at = search_from + rel;
        // Walk left over the local part.
        let mut start = at;
        while start > 0 {
            let prev = text[..start].chars().next_back().unwrap();
            if !is_local(prev) {
                break;
            }
            start -= prev.len_utf8();
        }
        if start < at {
            // Include a `macro|` prefix if it immediately precedes the local part.
            let token_start = if text[..start].ends_with("macro|") {
                start - "macro|".len()
            } else {
                start
            };
            let end = at + DOMAIN.len();
            tokens.push(text[token_start..end].to_string());
        }
        search_from = at + DOMAIN.len();
    }
    tokens.sort_by_key(|token| std::cmp::Reverse(token.len()));
    tokens.dedup();
    tokens
}

/// Replaces every `…@macro.com` email in `text` with its fictitious mapping.
fn anonymize(text: &str) -> String {
    let mut out = text.to_string();
    for token in collect_macro_emails(text) {
        out = out.replace(&token, &fake_for(&token));
    }
    out
}

/// Anonymizes a task's property values by scrubbing emails from the serialized
/// JSON and parsing it back.
fn anonymize_properties(properties: &serde_json::Value) -> serde_json::Value {
    let serialized = properties.to_string();
    serde_json::from_str(&anonymize(&serialized)).unwrap_or_else(|_| properties.clone())
}

fn is_empty_json_array(value: &serde_json::Value) -> bool {
    value.as_array().is_some_and(|array| array.is_empty())
}
