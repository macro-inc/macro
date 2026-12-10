mod target;
#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::future::Future;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use futures::stream::{self, StreamExt as _};
use macro_env::Environment;
use regex::Regex;
use rootcause::{Report, report};
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    ConfigError, FetchBatchSize, PrefetchBatches, ProgressBatchSize, SslMode, TargetRefusal,
    ValidatedPostgresTarget, ValidatedSfsDomain, derive_processed_file_path, parse_postgres_url,
    resolve_fetch_batch_size, resolve_message_ids_file, resolve_prefetch_batches,
    resolve_progress_batch_size, resolve_sfs_domain, resolve_used_uuids_file,
    validate_ambient_environment, validate_distinct_paths, validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{
    default_sfs_domain_for_environment, same_environment, validate_file_path, validate_sfs_domain,
};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    OperationalFailure,
    Refused,
}

/// A scanned email message row containing its ID and optional sanitized HTML body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MessageBody {
    pub(crate) id: Uuid,
    pub(crate) body_html_sanitized: Option<String>,
}

/// Narrow read-only database port for scanning email messages.
pub(crate) trait MessageScanStore: Send + Sync {
    fn fetch_all_message_ids(&self) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn fetch_message_bodies_batch(
        &self,
        message_ids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<MessageBody>, Report>> + Send;
}

/// Narrow artifact filesystem port for message ID caching, UUID output, and resume tracking.
pub(crate) trait ScanArtifactStore: Send + Sync {
    fn load_cached_message_ids(
        &self,
    ) -> impl Future<Output = Result<Option<Vec<Uuid>>, Report>> + Send;

    fn save_message_ids(&self, ids: &[Uuid]) -> impl Future<Output = Result<(), Report>> + Send;

    fn load_existing_used_uuids(
        &self,
    ) -> impl Future<Output = Result<HashSet<Uuid>, Report>> + Send;

    fn load_processed_message_ids(
        &self,
    ) -> impl Future<Output = Result<HashSet<Uuid>, Report>> + Send;

    fn reset_outputs_for_overwrite(&self) -> impl Future<Output = Result<(), Report>> + Send;

    fn append_used_uuids(&self, uuids: &[Uuid]) -> impl Future<Output = Result<(), Report>> + Send;

    fn append_processed_message_ids(
        &self,
        ids: &[Uuid],
    ) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Compiled extractor matching SFS file URLs for a validated SFS domain.
#[derive(Debug)]
pub(crate) struct SfsUuidExtractor {
    regex: Regex,
}

impl SfsUuidExtractor {
    /// Compile the URL-matching regex once for the validated SFS domain.
    pub(crate) fn new(sfs_domain: &ValidatedSfsDomain) -> Result<Self, Report> {
        let escaped_domain = regex::escape(sfs_domain.as_str());
        let port_clause = if sfs_domain.has_explicit_port() {
            ""
        } else {
            r"(?::\d+)?"
        };

        // Match exact host boundary (optional port when domain has none) followed by a path
        // segment ending in a standard hyphenated UUID.
        let pattern = format!(
            r#"(?i:https?://{escaped_domain}){port_clause}/(?:[^\s"'<>]*?/)?([0-9a-fA-F]{{8}}-[0-9a-fA-F]{{4}}-[0-9a-fA-F]{{4}}-[0-9a-fA-F]{{4}}-[0-9a-fA-F]{{12}})"#
        );

        let regex = Regex::new(&pattern)
            .map_err(|_| report!("failed to compile SFS URL pattern for domain"))?;

        Ok(Self { regex })
    }

    /// Extract and deduplicate all valid SFS UUIDs referenced in `html`.
    pub(crate) fn extract(&self, html: &str) -> HashSet<Uuid> {
        let mut uuids = HashSet::new();
        let bytes = html.as_bytes();

        for captures in self.regex.captures_iter(html) {
            let Some(uuid_match) = captures.get(1) else {
                continue;
            };

            // Reject UUID prefixes that continue into longer hex or hyphenated tokens.
            if bytes
                .get(uuid_match.end())
                .is_some_and(|byte| byte.is_ascii_hexdigit() || *byte == b'-')
            {
                continue;
            }

            if let Ok(uuid) = Uuid::parse_str(uuid_match.as_str()) {
                uuids.insert(uuid);
            }
        }

        uuids
    }
}

/// Validated run parameters passed into the scan use case.
#[derive(Clone, Debug)]
pub(crate) struct FindUsedSfsRequest {
    pub(crate) environment: Environment,
    pub(crate) database: String,
    pub(crate) sfs_domain: ValidatedSfsDomain,
    pub(crate) message_ids_file: PathBuf,
    pub(crate) used_uuids_file: PathBuf,
    pub(crate) processed_file: PathBuf,
    pub(crate) fetch_batch_size: FetchBatchSize,
    pub(crate) progress_batch_size: ProgressBatchSize,
    pub(crate) prefetch_batches: PrefetchBatches,
    pub(crate) overwrite: bool,
    pub(crate) replacing_existing_output: bool,
}

/// Progress snapshot emitted to stderr diagnostics during the scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScanProgress {
    pub(crate) batch_index: usize,
    pub(crate) total_batches: usize,
    pub(crate) messages_processed: usize,
    pub(crate) total_to_process: usize,
    pub(crate) total_unique_uuids: usize,
    pub(crate) new_uuids_this_run: usize,
    pub(crate) fetch_duration: Duration,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct FindUsedSfsReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) database: String,
    pub(crate) sfs_domain: String,
    pub(crate) message_ids_file: String,
    pub(crate) used_uuids_file: String,
    pub(crate) processed_file: String,
    pub(crate) fetch_batch_size: usize,
    pub(crate) progress_batch_size: usize,
    pub(crate) prefetch_batches: usize,
    pub(crate) overwrite: bool,
    pub(crate) message_ids_from_cache: bool,
    pub(crate) total_message_ids: usize,
    pub(crate) previously_processed: usize,
    pub(crate) messages_processed: usize,
    pub(crate) existing_uuids_loaded: usize,
    pub(crate) new_uuids_found: usize,
    pub(crate) total_unique_uuids: usize,
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

/// Run the resumable, bounded-prefetch email HTML scan to discover referenced SFS UUIDs.
pub(crate) async fn run_find_used_sfs<M, A, F>(
    db_store: &M,
    artifact_store: &A,
    request: FindUsedSfsRequest,
    mut on_progress: F,
) -> Result<FindUsedSfsReport, Report>
where
    M: MessageScanStore,
    A: ScanArtifactStore,
    F: FnMut(ScanProgress),
{
    let extractor = SfsUuidExtractor::new(&request.sfs_domain)?;

    let (message_ids, message_ids_from_cache) =
        match artifact_store.load_cached_message_ids().await? {
            Some(cached_ids) => {
                tracing::info!(
                    count = cached_ids.len(),
                    "loaded cached message IDs from file"
                );
                (cached_ids, true)
            }
            None => {
                let fetched_ids = db_store.fetch_all_message_ids().await?;
                tracing::info!(
                    count = fetched_ids.len(),
                    "fetched all message IDs from PostgreSQL"
                );
                artifact_store.save_message_ids(&fetched_ids).await?;
                (fetched_ids, false)
            }
        };

    if request.overwrite && request.replacing_existing_output {
        artifact_store.reset_outputs_for_overwrite().await?;
    }

    let mut all_found_uuids = artifact_store.load_existing_used_uuids().await?;
    let existing_uuids_loaded = all_found_uuids.len();

    let processed_ids = artifact_store.load_processed_message_ids().await?;
    let previously_processed = processed_ids.len();

    let total_message_ids = message_ids.len();
    let ids_to_process: Vec<Uuid> = message_ids
        .into_iter()
        .filter(|id| !processed_ids.contains(id))
        .collect();
    let total_to_process = ids_to_process.len();

    tracing::info!(
        total_message_ids,
        previously_processed,
        remaining = total_to_process,
        existing_uuids_loaded,
        "starting email body scan for SFS UUIDs"
    );

    let fetch_batch_size = request.fetch_batch_size.get();
    let progress_batch_size = request.progress_batch_size.get();
    let prefetch_batches = request.prefetch_batches.get();

    let mut messages_processed = 0usize;
    let mut new_uuids_found = 0usize;
    let mut processed_since_progress = 0usize;

    let chunks: Vec<&[Uuid]> = ids_to_process.chunks(fetch_batch_size).collect();
    let total_batches = chunks.len();

    let mut prefetched_stream = stream::iter(chunks.into_iter().enumerate().map(
        |(idx, chunk)| async move {
            let started = Instant::now();
            let result = db_store.fetch_message_bodies_batch(chunk).await;
            (idx + 1, chunk, result, started.elapsed())
        },
    ))
    .buffered(prefetch_batches);

    while let Some((batch_index, chunk, batch_result, fetch_duration)) =
        prefetched_stream.next().await
    {
        let bodies = batch_result?;
        let batch_len = bodies.len();
        let mut newly_discovered_in_batch = Vec::new();

        for message in bodies {
            let Some(html) = message.body_html_sanitized.as_deref() else {
                continue;
            };

            for uuid in extractor.extract(html) {
                if all_found_uuids.insert(uuid) {
                    newly_discovered_in_batch.push(uuid);
                }
            }
        }

        if !newly_discovered_in_batch.is_empty() {
            newly_discovered_in_batch.sort_unstable();
            artifact_store
                .append_used_uuids(&newly_discovered_in_batch)
                .await?;
            new_uuids_found += newly_discovered_in_batch.len();
        }

        artifact_store.append_processed_message_ids(chunk).await?;

        messages_processed += batch_len;
        processed_since_progress += batch_len;

        let is_final_batch = batch_index == total_batches;
        if processed_since_progress >= progress_batch_size
            || (is_final_batch && processed_since_progress > 0)
        {
            on_progress(ScanProgress {
                batch_index,
                total_batches,
                messages_processed,
                total_to_process,
                total_unique_uuids: all_found_uuids.len(),
                new_uuids_this_run: new_uuids_found,
                fetch_duration,
            });
            processed_since_progress = 0;
        }
    }

    Ok(FindUsedSfsReport {
        environment: request.environment,
        database: request.database,
        sfs_domain: request.sfs_domain.as_str().to_owned(),
        message_ids_file: request.message_ids_file.display().to_string(),
        used_uuids_file: request.used_uuids_file.display().to_string(),
        processed_file: request.processed_file.display().to_string(),
        fetch_batch_size,
        progress_batch_size,
        prefetch_batches,
        overwrite: request.overwrite,
        message_ids_from_cache,
        total_message_ids,
        previously_processed,
        messages_processed,
        existing_uuids_loaded,
        new_uuids_found,
        total_unique_uuids: all_found_uuids.len(),
    })
}
