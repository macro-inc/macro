mod target;
#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::future::Future;

use email_utils::body_replyless::reply_snippet;
use futures::stream::{self, StreamExt};
use macro_env::Environment;
use rootcause::{Report, report};
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    BackfillMode, Concurrency, ConfigError, LinkSelection, LinkSelectionError, SslMode,
    TargetRefusal, ValidatedPostgresTarget, parse_concurrency, parse_postgres_url,
    resolve_concurrency, resolve_link_selection, validate_ambient_environment,
    validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{MAX_CONCURRENCY, same_environment};

pub(crate) const PAGE_SIZE: i64 = 500;

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    StaleSnippetsFound,
    Refused,
}

/// Stored Outlook message fields required to recompute its reply snippet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredMessage {
    pub(crate) id: Uuid,
    pub(crate) provider_id: String,
    pub(crate) subject: Option<String>,
    pub(crate) body_html_sanitized: Option<String>,
    pub(crate) body_text: Option<String>,
    pub(crate) snippet: Option<String>,
}

/// A stale snippet update guarded by the previously observed stored snippet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SnippetUpdate {
    pub(crate) message_id: Uuid,
    pub(crate) previous_snippet: Option<String>,
    pub(crate) new_snippet: String,
}

/// Narrow outbound port for reading Outlook messages and updating stale snippets.
pub(crate) trait OutlookSnippetStore: Send + Sync {
    fn list_outlook_links(
        &self,
        requested: Option<&[Uuid]>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn fetch_message_page(
        &self,
        link_id: Uuid,
        after_provider_id: &str,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<StoredMessage>, Report>> + Send;

    fn apply_snippet_updates(
        &self,
        updates: &[SnippetUpdate],
    ) -> impl Future<Output = Result<u64, Report>> + Send;
}

/// Metadata identifying the snippet backfill run included in the structured report.
#[derive(Clone, Debug)]
pub(crate) struct BackfillRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) concurrency: Concurrency,
    pub(crate) fail_on_stale: bool,
}

/// Counters collected while processing a single Outlook link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LinkStats {
    pub(crate) pages: u64,
    pub(crate) messages_scanned: u64,
    pub(crate) stale_snippets: u64,
    pub(crate) updated_snippets: u64,
}

/// Per-link result recorded in the structured report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LinkResult {
    pub(crate) link_id: Uuid,
    pub(crate) status: &'static str,
    pub(crate) pages: u64,
    pub(crate) messages_scanned: u64,
    pub(crate) stale_snippets: u64,
    pub(crate) updated_snippets: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct BackfillReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    #[serde(serialize_with = "serialize_mode")]
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) concurrency: usize,
    pub(crate) fail_on_stale: bool,
    pub(crate) total_links: usize,
    pub(crate) succeeded_links: usize,
    pub(crate) failed_links: usize,
    pub(crate) total_pages: u64,
    pub(crate) total_messages_scanned: u64,
    pub(crate) total_stale_snippets: u64,
    pub(crate) total_updated_snippets: u64,
    pub(crate) failures: Vec<Uuid>,
    pub(crate) results: Vec<LinkResult>,
}

impl BackfillReport {
    /// Aggregate raw per-link backfill results into summary counts.
    pub(crate) fn from_results(
        request: BackfillRequest,
        raw_results: Vec<(Uuid, Result<LinkStats, Report>)>,
    ) -> Self {
        let total_links = raw_results.len();
        let mut succeeded_links = 0usize;
        let mut total_pages = 0u64;
        let mut total_messages_scanned = 0u64;
        let mut total_stale_snippets = 0u64;
        let mut total_updated_snippets = 0u64;
        let mut failures = Vec::new();
        let mut results = Vec::with_capacity(total_links);

        for (link_id, result) in raw_results {
            match result {
                Ok(stats) => {
                    succeeded_links += 1;
                    total_pages += stats.pages;
                    total_messages_scanned += stats.messages_scanned;
                    total_stale_snippets += stats.stale_snippets;
                    total_updated_snippets += stats.updated_snippets;
                    results.push(LinkResult {
                        link_id,
                        status: "ok",
                        pages: stats.pages,
                        messages_scanned: stats.messages_scanned,
                        stale_snippets: stats.stale_snippets,
                        updated_snippets: stats.updated_snippets,
                        error: None,
                    });
                }
                Err(error) => {
                    failures.push(link_id);
                    results.push(LinkResult {
                        link_id,
                        status: "failed",
                        pages: 0,
                        messages_scanned: 0,
                        stale_snippets: 0,
                        updated_snippets: 0,
                        error: Some(error.format_current_context().to_string()),
                    });
                }
            }
        }

        let failed_links = failures.len();

        Self {
            environment: request.environment,
            mode: request.mode,
            database: request.database,
            concurrency: request.concurrency.get(),
            fail_on_stale: request.fail_on_stale,
            total_links,
            succeeded_links,
            failed_links,
            total_pages,
            total_messages_scanned,
            total_stale_snippets,
            total_updated_snippets,
            failures,
            results,
        }
    }

    /// Map aggregate report counts to a process-level outcome.
    pub(crate) fn outcome(&self) -> Outcome {
        if !self.failures.is_empty() {
            return Outcome::PartialFailure;
        }

        if self.fail_on_stale && self.mode == BackfillMode::DryRun && self.total_stale_snippets > 0
        {
            return Outcome::StaleSnippetsFound;
        }

        Outcome::Success
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

fn serialize_mode<S: Serializer>(mode: &BackfillMode, serializer: S) -> Result<S::Ok, S::Error> {
    let label = match mode {
        BackfillMode::DryRun => "dry-run",
        BackfillMode::Execute => "execute",
    };
    serializer.serialize_str(label)
}

/// Compute the stale snippet updates for a page of stored Outlook messages.
///
/// Messages whose stored bodies yield no reply snippet keep their existing snippet,
/// matching Outlook ingest behavior.
pub(crate) fn plan_snippet_updates(messages: Vec<StoredMessage>) -> Vec<SnippetUpdate> {
    let mut updates = Vec::new();
    for message in messages {
        let Some(new_snippet) = reply_snippet(
            message.subject.as_deref(),
            message.body_html_sanitized.as_deref(),
            message.body_text.as_deref(),
        ) else {
            continue;
        };

        if message.snippet.as_ref() != Some(&new_snippet) {
            updates.push(SnippetUpdate {
                message_id: message.id,
                previous_snippet: message.snippet,
                new_snippet,
            });
        }
    }
    updates
}

/// Run the Outlook snippet backfill use case through the narrow store port.
#[tracing::instrument(
    name = "email.backfill_outlook_snippets",
    skip(store, request, selection),
    fields(links),
    err
)]
pub(crate) async fn execute_backfill<S: OutlookSnippetStore>(
    store: &S,
    request: BackfillRequest,
    selection: LinkSelection,
) -> Result<BackfillReport, Report> {
    let links = store.list_outlook_links(selection.as_requested()).await?;
    tracing::Span::current().record("links", links.len());

    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        links = links.len(),
        concurrency = request.concurrency.get(),
        mode = ?request.mode,
        "outlook snippet backfill starting"
    );

    let mode = request.mode;
    let mut indexed_results: Vec<(usize, Uuid, Result<LinkStats, Report>)> =
        stream::iter(links.into_iter().enumerate())
            .map(|(index, link_id)| async move {
                (index, link_id, backfill_link(store, link_id, mode).await)
            })
            .buffer_unordered(request.concurrency.get())
            .collect()
            .await;

    indexed_results.sort_by_key(|(index, _, _)| *index);
    let raw_results = indexed_results
        .into_iter()
        .map(|(_, link_id, result)| (link_id, result))
        .collect();

    let report = BackfillReport::from_results(request, raw_results);

    tracing::info!(
        environment = %report.environment,
        mode = ?report.mode,
        links = report.total_links,
        stale_snippets = report.total_stale_snippets,
        updated_snippets = report.total_updated_snippets,
        failures = report.failed_links,
        "outlook snippet backfill finished"
    );

    Ok(report)
}

/// Page a single link's Outlook messages by `provider_id`, the only order the
/// `(link_id, provider_id)` index serves, and either count or rewrite stale snippets.
#[tracing::instrument(
    name = "email.backfill_outlook_snippets.link",
    skip(store),
    fields(pages, messages_scanned, stale_snippets, updated_snippets),
    err
)]
async fn backfill_link<S: OutlookSnippetStore>(
    store: &S,
    link_id: Uuid,
    mode: BackfillMode,
) -> Result<LinkStats, Report> {
    let mut after = String::new();
    let mut seen_cursors = HashSet::new();
    let mut stats = LinkStats::default();

    loop {
        let page = store.fetch_message_page(link_id, &after, PAGE_SIZE).await?;
        let Some(last) = page.last() else {
            let span = tracing::Span::current();
            span.record("pages", stats.pages);
            span.record("messages_scanned", stats.messages_scanned);
            span.record("stale_snippets", stats.stale_snippets);
            span.record("updated_snippets", stats.updated_snippets);
            tracing::info!(
                pages = stats.pages,
                messages_scanned = stats.messages_scanned,
                stale_snippets = stats.stale_snippets,
                updated_snippets = stats.updated_snippets,
                "link done"
            );
            return Ok(stats);
        };

        // Guard against empty, stalled, or cyclic cursors without assuming Rust
        // UTF-8 byte order matches PostgreSQL's database collation (e.g. en_US.UTF-8).
        let next_after = last.provider_id.clone();
        if next_after.is_empty() || next_after == after || !seen_cursors.insert(next_after.clone())
        {
            return Err(report!(
                "message pagination cursor did not advance for link {link_id}"
            ));
        }

        after = next_after;
        stats.pages += 1;
        stats.messages_scanned += page.len() as u64;

        let updates = plan_snippet_updates(page);
        stats.stale_snippets += updates.len() as u64;

        if mode == BackfillMode::Execute && !updates.is_empty() {
            stats.updated_snippets += store.apply_snippet_updates(&updates).await?;
        }
    }
}
