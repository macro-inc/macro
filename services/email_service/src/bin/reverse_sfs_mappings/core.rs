mod target;
#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::sync::LazyLock;

use macro_env::Environment;
use regex::Regex;
use rootcause::Report;
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    BatchSize, ConfigError, LinkScope, ScopeKind, SslMode, TargetRefusal, ValidatedPostgresTarget,
    parse_postgres_url, resolve_batch_size, resolve_offset, resolve_scope,
    validate_ambient_environment, validate_execute_scope_presence, validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{parse_link_ids_env, same_environment};

const SFS_URL_PATTERN: &str = r#"https?://[^\s"'<>]*static-file-service[^\s"'<>]*"#;

static SFS_URL_REGEX: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(SFS_URL_PATTERN).ok());

/// Execution mode for `reverse_sfs_mappings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Mode {
    DryRun,
    Execute,
}

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    Refused,
}

/// A scanned message row with its ID and optional sanitized HTML body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageRow {
    pub(crate) id: Uuid,
    pub(crate) body_html_sanitized: Option<String>,
}

/// A mapping row from `public.email_sfs_mappings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SfsMapping {
    pub(crate) source: String,
    pub(crate) destination: String,
}

/// A computed HTML update ready to persist for one message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageHtmlUpdate {
    pub(crate) id: Uuid,
    pub(crate) body_html_sanitized: String,
}

/// Narrow outbound database port for scanning and updating email message HTML bodies.
pub(crate) trait ReverseSfsStore: Send + Sync {
    fn count_messages(
        &self,
        scope: &LinkScope,
    ) -> impl Future<Output = Result<usize, Report>> + Send;

    fn fetch_message_ids_for_link(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn fetch_all_message_ids(&self) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn fetch_messages_by_ids(
        &self,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<MessageRow>, Report>> + Send;

    fn lookup_source_urls_bulk(
        &self,
        destination_urls: &[String],
    ) -> impl Future<Output = Result<Vec<SfsMapping>, Report>> + Send;

    fn bulk_update_message_html(
        &self,
        updates: &[MessageHtmlUpdate],
    ) -> impl Future<Output = Result<u64, Report>> + Send;
}

/// Validated run parameters passed into the reversal use case.
#[derive(Clone, Debug)]
pub(crate) struct ReverseSfsRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: Mode,
    pub(crate) database: String,
    pub(crate) scope: LinkScope,
    pub(crate) batch_size: BatchSize,
    pub(crate) offset: usize,
}

/// Progress snapshot emitted to stderr diagnostics after each processed batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReverseSfsProgress {
    pub(crate) messages_scanned: usize,
    pub(crate) total_messages: usize,
    pub(crate) messages_would_update: usize,
    pub(crate) messages_updated: usize,
    pub(crate) urls_reversed: usize,
    pub(crate) urls_not_found: usize,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReverseSfsReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) mode: Mode,
    pub(crate) database: String,
    pub(crate) scope: ScopeKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) link_count: Option<usize>,
    pub(crate) batch_size: usize,
    pub(crate) offset: usize,
    pub(crate) total_messages: usize,
    pub(crate) messages_scanned: usize,
    pub(crate) messages_with_sfs_urls: usize,
    pub(crate) messages_would_update: usize,
    pub(crate) messages_updated: usize,
    pub(crate) urls_reversed: usize,
    pub(crate) urls_not_found: usize,
}

impl ReverseSfsReport {
    pub(crate) fn outcome(&self) -> Outcome {
        if self.mode == Mode::Execute && self.messages_updated < self.messages_would_update {
            Outcome::PartialFailure
        } else {
            Outcome::Success
        }
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

/// Extract all URLs containing `"static-file-service"` from an HTML string.
pub(crate) fn extract_sfs_urls(html: &str) -> Vec<String> {
    let Some(re) = SFS_URL_REGEX.as_ref() else {
        return Vec::new();
    };
    re.find_iter(html).map(|m| m.as_str().to_owned()).collect()
}

/// Put `source_url` back where `sfs_url` appears in `html`.
///
/// The mapping stores the decoded attribute value, so it is escaped again for
/// double-quoted HTML attributes; written raw, a `"` in it would terminate the
/// attribute.
pub(crate) fn restore_source_url(html: &str, sfs_url: &str, source_url: &str) -> String {
    html.replace(
        sfs_url,
        &html_escape::encode_double_quoted_attribute(source_url),
    )
}

/// Result of computing SFS URL reversals for a single HTML message body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageReversal {
    pub(crate) new_html: String,
    pub(crate) urls_reversed: usize,
    pub(crate) urls_not_found: usize,
}

/// Compute reversed HTML and URL match counts for one message without mutating storage.
pub(crate) fn compute_message_reversal(
    html: &str,
    sfs_urls: &[String],
    mapping_map: &HashMap<&str, &str>,
) -> MessageReversal {
    let mut new_html = html.to_owned();
    let mut urls_reversed = 0usize;
    let mut urls_not_found = 0usize;

    for sfs_url in sfs_urls {
        if let Some(source_url) = mapping_map.get(sfs_url.as_str()) {
            new_html = restore_source_url(&new_html, sfs_url, source_url);
            urls_reversed += 1;
        } else {
            urls_not_found += 1;
        }
    }

    MessageReversal {
        new_html,
        urls_reversed,
        urls_not_found,
    }
}

#[derive(Default)]
struct RunStats {
    messages_scanned: usize,
    messages_with_sfs_urls: usize,
    messages_would_update: usize,
    messages_updated: usize,
    urls_reversed: usize,
    urls_not_found: usize,
}

/// Scan messages for SFS URLs, look up original source URLs, and optionally persist updates.
///
/// In `Mode::DryRun`, computes all reversals and counts without calling
/// `ReverseSfsStore::bulk_update_message_html`.
pub(crate) async fn run_reverse_sfs<S, F>(
    store: &S,
    request: ReverseSfsRequest,
    mut on_progress: F,
) -> Result<ReverseSfsReport, Report>
where
    S: ReverseSfsStore,
    F: FnMut(ReverseSfsProgress),
{
    let batch_size = request.batch_size.get();
    let mut stats = RunStats::default();

    let total_messages = match &request.scope {
        LinkScope::Links(link_ids) => {
            let grand_total = store.count_messages(&request.scope).await?;

            for (link_idx, &link_id) in link_ids.iter().enumerate() {
                let ids = store.fetch_message_ids_for_link(link_id).await?;
                tracing::info!(
                    link_id = %link_id,
                    link_index = link_idx + 1,
                    link_total = link_ids.len(),
                    messages_found = ids.len(),
                    "fetched message IDs for link"
                );

                // Apply starting offset only to the first link_id to match resume behavior.
                let skip = if link_idx == 0 { request.offset } else { 0 };
                let ids_to_process = &ids[skip.min(ids.len())..];

                process_id_batches(
                    store,
                    request.mode,
                    ids_to_process,
                    batch_size,
                    grand_total,
                    &mut stats,
                    &mut on_progress,
                )
                .await?;
            }

            grand_total
        }
        LinkScope::AllLinks => {
            let all_ids = store.fetch_all_message_ids().await?;
            let grand_total = all_ids.len();
            tracing::info!(
                total_messages = grand_total,
                offset = request.offset,
                "fetched all message IDs"
            );

            let ids_to_process = &all_ids[request.offset.min(grand_total)..];

            process_id_batches(
                store,
                request.mode,
                ids_to_process,
                batch_size,
                grand_total,
                &mut stats,
                &mut on_progress,
            )
            .await?;

            grand_total
        }
    };

    Ok(ReverseSfsReport {
        environment: request.environment,
        mode: request.mode,
        database: request.database,
        scope: request.scope.kind(),
        link_count: request.scope.link_count(),
        batch_size,
        offset: request.offset,
        total_messages,
        messages_scanned: stats.messages_scanned,
        messages_with_sfs_urls: stats.messages_with_sfs_urls,
        messages_would_update: stats.messages_would_update,
        messages_updated: stats.messages_updated,
        urls_reversed: stats.urls_reversed,
        urls_not_found: stats.urls_not_found,
    })
}

/// Process pre-fetched message IDs in batches while prefetching the next batch concurrently.
async fn process_id_batches<S, F>(
    store: &S,
    mode: Mode,
    ids: &[Uuid],
    batch_size: usize,
    total_messages: usize,
    stats: &mut RunStats,
    on_progress: &mut F,
) -> Result<(), Report>
where
    S: ReverseSfsStore,
    F: FnMut(ReverseSfsProgress),
{
    let chunks: Vec<&[Uuid]> = ids.chunks(batch_size).collect();
    if chunks.is_empty() {
        return Ok(());
    }

    let mut current_batch = store.fetch_messages_by_ids(chunks[0]).await?;

    for chunk_idx in 0..chunks.len() {
        let (batch_result, next_batch_result) = if let Some(next_ids) = chunks.get(chunk_idx + 1) {
            let (batch_res, next_res) = futures::future::join(
                process_batch(store, mode, &current_batch, stats),
                store.fetch_messages_by_ids(next_ids),
            )
            .await;
            (batch_res, Some(next_res))
        } else {
            (
                process_batch(store, mode, &current_batch, stats).await,
                None,
            )
        };

        batch_result?;

        if !current_batch.is_empty() {
            on_progress(ReverseSfsProgress {
                messages_scanned: stats.messages_scanned,
                total_messages,
                messages_would_update: stats.messages_would_update,
                messages_updated: stats.messages_updated,
                urls_reversed: stats.urls_reversed,
                urls_not_found: stats.urls_not_found,
            });
        }

        if let Some(next_res) = next_batch_result {
            current_batch = next_res?;
        }
    }

    Ok(())
}

/// Process a single message batch: extract SFS URLs, bulk lookup, compute HTML reversals,
/// and bulk update when running in `Mode::Execute`.
async fn process_batch<S: ReverseSfsStore>(
    store: &S,
    mode: Mode,
    batch: &[MessageRow],
    stats: &mut RunStats,
) -> Result<(), Report> {
    if batch.is_empty() {
        return Ok(());
    }

    stats.messages_scanned += batch.len();

    let mut unique_sfs_urls: HashSet<String> = HashSet::new();
    let mut lookup_urls: Vec<String> = Vec::new();
    let mut messages_with_urls: Vec<(Uuid, &str, Vec<String>)> = Vec::new();

    for message in batch {
        let Some(html) = message.body_html_sanitized.as_deref() else {
            continue;
        };

        let sfs_urls = extract_sfs_urls(html);
        if sfs_urls.is_empty() {
            continue;
        }

        for url in &sfs_urls {
            if unique_sfs_urls.insert(url.clone()) {
                lookup_urls.push(url.clone());
            }
        }

        messages_with_urls.push((message.id, html, sfs_urls));
    }

    if messages_with_urls.is_empty() {
        return Ok(());
    }

    stats.messages_with_sfs_urls += messages_with_urls.len();

    let mappings = store.lookup_source_urls_bulk(&lookup_urls).await?;
    let mapping_map: HashMap<&str, &str> = mappings
        .iter()
        .map(|mapping| (mapping.destination.as_str(), mapping.source.as_str()))
        .collect();

    let mut updates: Vec<MessageHtmlUpdate> = Vec::new();
    for (message_id, html, sfs_urls) in messages_with_urls {
        let reversal = compute_message_reversal(html, &sfs_urls, &mapping_map);
        stats.urls_reversed += reversal.urls_reversed;
        stats.urls_not_found += reversal.urls_not_found;

        if reversal.urls_not_found > 0 {
            tracing::warn!(
                message_id = %message_id,
                urls_not_found = reversal.urls_not_found,
                "SFS URLs in message body had no email_sfs_mappings entry"
            );
        }

        if reversal.urls_reversed > 0 {
            stats.messages_would_update += 1;
            updates.push(MessageHtmlUpdate {
                id: message_id,
                body_html_sanitized: reversal.new_html,
            });
        }
    }

    if mode == Mode::Execute && !updates.is_empty() {
        let attempted = updates.len();
        let rows_affected = store.bulk_update_message_html(&updates).await?;
        let updated = usize::try_from(rows_affected).unwrap_or(usize::MAX);
        stats.messages_updated += updated;

        if updated < attempted {
            tracing::warn!(
                attempted,
                rows_affected = updated,
                "bulk update affected fewer email_messages rows than expected"
            );
        } else {
            tracing::info!(
                attempted,
                rows_affected = updated,
                "bulk updated email_messages HTML bodies"
            );
        }
    }

    Ok(())
}
