mod target;
#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::future::Future;
use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};

use futures::stream::{Stream, StreamExt as _, TryStreamExt as _};
use macro_env::Environment;
use rootcause::Report;
use serde::{Serialize, Serializer};
use thiserror::Error;
use uuid::Uuid;

pub(crate) use target::{
    BatchSize, ConfigError, SslMode, TargetRefusal, ValidatedDestinationUrlPrefix,
    ValidatedInternalAuthKey, ValidatedPostgresTarget, ValidatedSfsUrl, parse_postgres_url,
    resolve_batch_size, resolve_concurrency, resolve_destination_url_prefix, resolve_sfs_url,
    resolve_uuids_file, validate_ambient_environment, validate_internal_auth_key,
    validate_process_overrides, validate_uuids_file_path,
};
#[cfg(test)]
pub(crate) use target::{same_environment, validate_destination_url_prefix, validate_sfs_url};

const PROGRESS_INTERVAL: usize = 100;

/// Execution mode for the SFS cleanup CLI.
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

/// Validation failure while reading the UUIDs input file.
///
/// Messages intentionally never echo raw file lines in case an operator
/// passes a file containing credentials or user data.
#[derive(Debug, Error, PartialEq, Eq)]
pub(crate) enum UuidFileError {
    #[error("line {line} in UUIDs file is not a valid UUID")]
    InvalidUuid { line: usize },
}

/// Parse one line from the UUIDs input file.
///
/// Blank and whitespace-only lines return `Ok(None)`. Any non-empty line must
/// be a strict ASCII UUID (no braces, URN prefixes, slashes, or path traversal).
pub(crate) fn parse_uuid_line(
    line: &str,
    line_number: usize,
) -> Result<Option<Uuid>, UuidFileError> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    if !trimmed
        .bytes()
        .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    {
        return Err(UuidFileError::InvalidUuid { line: line_number });
    }

    let uuid =
        Uuid::parse_str(trimmed).map_err(|_| UuidFileError::InvalidUuid { line: line_number })?;

    Ok(Some(uuid))
}

/// Outcome of deleting a single file from Static File Service.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SfsItemOutcome {
    Deleted,
    AlreadyDeleted,
    Failed(String),
}

/// Per-file result returned by `SfsDeleter::bulk_delete`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BulkDeleteItem {
    pub(crate) file_id: Uuid,
    pub(crate) outcome: SfsItemOutcome,
}

/// Outbound port for deleting files from Static File Service.
pub(crate) trait SfsDeleter: Send + Sync {
    fn bulk_delete(
        &self,
        uuids: &[Uuid],
    ) -> impl Future<Output = Result<Vec<BulkDeleteItem>, Report>> + Send;

    fn delete_one(&self, uuid: Uuid) -> impl Future<Output = SfsItemOutcome> + Send;
}

/// Outbound port for deleting rows from `public.email_sfs_mappings`.
pub(crate) trait MappingStore: Send + Sync {
    fn bulk_delete_mappings(
        &self,
        destination_urls: &[String],
    ) -> impl Future<Output = Result<u64, Report>> + Send;

    fn delete_mapping(
        &self,
        destination_url: &str,
    ) -> impl Future<Output = Result<u64, Report>> + Send;
}

/// Metadata identifying the validated cleanup target and run parameters.
#[derive(Clone, Debug)]
pub(crate) struct CleanupRequest {
    pub(crate) environment: Environment,
    pub(crate) database: Option<String>,
    pub(crate) sfs_url: String,
    pub(crate) destination_url_prefix: String,
    pub(crate) uuids_file: String,
    pub(crate) batch_size: BatchSize,
    pub(crate) concurrency: NonZeroUsize,
    pub(crate) total_uuids: usize,
}

/// Periodic progress snapshot emitted to stderr diagnostics during execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CleanupProgress {
    pub(crate) processed: usize,
    pub(crate) total: usize,
    pub(crate) sfs_deleted: usize,
    pub(crate) sfs_already_deleted: usize,
    pub(crate) sfs_failed: usize,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CleanupReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    pub(crate) mode: Mode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) database: Option<String>,
    pub(crate) sfs_url: String,
    pub(crate) destination_url_prefix: String,
    pub(crate) uuids_file: String,
    pub(crate) batch_size: usize,
    pub(crate) concurrency: usize,
    pub(crate) total_uuids: usize,
    pub(crate) processed: usize,
    pub(crate) sfs_deleted: usize,
    pub(crate) sfs_already_deleted: usize,
    pub(crate) sfs_failed: usize,
    pub(crate) db_deleted: usize,
    pub(crate) db_failed: usize,
    pub(crate) read_errors: usize,
}

impl CleanupReport {
    pub(crate) fn outcome(&self) -> Outcome {
        if self.sfs_failed > 0 || self.db_failed > 0 || self.read_errors > 0 {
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

/// Build the dry-run report without opening any database or SFS connections.
pub(crate) fn build_dry_run_report(request: CleanupRequest) -> CleanupReport {
    CleanupReport {
        environment: request.environment,
        mode: Mode::DryRun,
        database: request.database,
        sfs_url: request.sfs_url,
        destination_url_prefix: request.destination_url_prefix,
        uuids_file: request.uuids_file,
        batch_size: request.batch_size.get(),
        concurrency: request.concurrency.get(),
        total_uuids: request.total_uuids,
        processed: 0,
        sfs_deleted: 0,
        sfs_already_deleted: 0,
        sfs_failed: 0,
        db_deleted: 0,
        db_failed: 0,
        read_errors: 0,
    }
}

/// Build a zero-work execute report when the validated UUID file is empty.
pub(crate) fn build_empty_execute_report(request: CleanupRequest) -> CleanupReport {
    CleanupReport {
        environment: request.environment,
        mode: Mode::Execute,
        database: request.database,
        sfs_url: request.sfs_url,
        destination_url_prefix: request.destination_url_prefix,
        uuids_file: request.uuids_file,
        batch_size: request.batch_size.get(),
        concurrency: request.concurrency.get(),
        total_uuids: 0,
        processed: 0,
        sfs_deleted: 0,
        sfs_already_deleted: 0,
        sfs_failed: 0,
        db_deleted: 0,
        db_failed: 0,
        read_errors: 0,
    }
}

struct DeletionCounters {
    sfs_deleted: AtomicUsize,
    sfs_already_deleted: AtomicUsize,
    sfs_failed: AtomicUsize,
    db_deleted: AtomicUsize,
    db_failed: AtomicUsize,
    processed: AtomicUsize,
    read_errors: AtomicUsize,
}

impl DeletionCounters {
    fn new() -> Self {
        Self {
            sfs_deleted: AtomicUsize::new(0),
            sfs_already_deleted: AtomicUsize::new(0),
            sfs_failed: AtomicUsize::new(0),
            db_deleted: AtomicUsize::new(0),
            db_failed: AtomicUsize::new(0),
            processed: AtomicUsize::new(0),
            read_errors: AtomicUsize::new(0),
        }
    }
}

/// Execute batched, bounded-concurrency SFS and PostgreSQL mapping deletions.
pub(crate) async fn run_cleanup_execute<S, M, St, F>(
    sfs: &S,
    mappings: &M,
    request: CleanupRequest,
    uuid_stream: St,
    on_progress: F,
) -> CleanupReport
where
    S: SfsDeleter,
    M: MappingStore,
    St: Stream<Item = Result<Uuid, Report>>,
    F: Fn(CleanupProgress) + Sync,
{
    let counters = DeletionCounters::new();
    let batch_size = request.batch_size.get();
    let concurrency = request.concurrency.get();
    let destination_prefix = &request.destination_url_prefix;
    let total_uuids = request.total_uuids;

    let stream = Box::pin(uuid_stream);
    stream
        .try_chunks(batch_size)
        .map(|chunk_result| {
            let counters = &counters;
            let on_progress = &on_progress;
            async move {
                match chunk_result {
                    Ok(uuids) if !uuids.is_empty() => {
                        process_bulk_batch(
                            uuids,
                            sfs,
                            mappings,
                            destination_prefix,
                            counters,
                            total_uuids,
                            on_progress,
                        )
                        .await;
                    }
                    Ok(_) => {}
                    Err(chunk_err) => {
                        counters.read_errors.fetch_add(1, Ordering::Relaxed);
                        tracing::error!(
                            error = %chunk_err.1,
                            "error reading UUIDs stream during cleanup"
                        );
                        if !chunk_err.0.is_empty() {
                            process_bulk_batch(
                                chunk_err.0,
                                sfs,
                                mappings,
                                destination_prefix,
                                counters,
                                total_uuids,
                                on_progress,
                            )
                            .await;
                        }
                    }
                }
            }
        })
        .buffer_unordered(concurrency)
        .for_each(|()| async {})
        .await;

    CleanupReport {
        environment: request.environment,
        mode: Mode::Execute,
        database: request.database,
        sfs_url: request.sfs_url,
        destination_url_prefix: request.destination_url_prefix,
        uuids_file: request.uuids_file,
        batch_size,
        concurrency,
        total_uuids,
        processed: counters.processed.load(Ordering::Relaxed),
        sfs_deleted: counters.sfs_deleted.load(Ordering::Relaxed),
        sfs_already_deleted: counters.sfs_already_deleted.load(Ordering::Relaxed),
        sfs_failed: counters.sfs_failed.load(Ordering::Relaxed),
        db_deleted: counters.db_deleted.load(Ordering::Relaxed),
        db_failed: counters.db_failed.load(Ordering::Relaxed),
        read_errors: counters.read_errors.load(Ordering::Relaxed),
    }
}

async fn process_bulk_batch<S, M, F>(
    uuids: Vec<Uuid>,
    sfs: &S,
    mappings: &M,
    destination_prefix: &str,
    counters: &DeletionCounters,
    total_uuids: usize,
    on_progress: &F,
) where
    S: SfsDeleter,
    M: MappingStore,
    F: Fn(CleanupProgress) + Sync,
{
    let batch_len = uuids.len();

    match sfs.bulk_delete(&uuids).await {
        Ok(items) => {
            let mut remaining: HashSet<Uuid> = uuids.iter().copied().collect();
            let mut deleted_destination_urls = Vec::new();

            for item in items {
                if !remaining.remove(&item.file_id) {
                    tracing::warn!(
                        file_id = %item.file_id,
                        "ignoring unexpected or duplicate file_id in SFS bulk delete response"
                    );
                    continue;
                }

                match item.outcome {
                    SfsItemOutcome::Deleted => {
                        counters.sfs_deleted.fetch_add(1, Ordering::Relaxed);
                        deleted_destination_urls
                            .push(format!("{destination_prefix}{}", item.file_id.hyphenated()));
                    }
                    SfsItemOutcome::AlreadyDeleted => {
                        counters.sfs_already_deleted.fetch_add(1, Ordering::Relaxed);
                    }
                    SfsItemOutcome::Failed(reason) => {
                        tracing::error!(
                            file_id = %item.file_id,
                            reason = %reason,
                            "failed to delete file from SFS"
                        );
                        counters.sfs_failed.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }

            if !remaining.is_empty() {
                tracing::error!(
                    missing_count = remaining.len(),
                    "SFS bulk delete response omitted requested file IDs"
                );
                counters
                    .sfs_failed
                    .fetch_add(remaining.len(), Ordering::Relaxed);
            }

            // Delete PostgreSQL mapping rows ONLY for files deleted from SFS.
            if !deleted_destination_urls.is_empty() {
                let expected = deleted_destination_urls.len();
                match mappings
                    .bulk_delete_mappings(&deleted_destination_urls)
                    .await
                {
                    Ok(deleted_rows) => {
                        let deleted_usize = usize::try_from(deleted_rows).unwrap_or(usize::MAX);
                        counters
                            .db_deleted
                            .fetch_add(deleted_usize, Ordering::Relaxed);
                        if deleted_usize < expected {
                            counters
                                .db_failed
                                .fetch_add(expected - deleted_usize, Ordering::Relaxed);
                        }
                    }
                    Err(error) => {
                        tracing::error!(
                            error = %error,
                            expected_count = expected,
                            "failed to bulk delete email_sfs_mappings rows"
                        );
                        counters.db_failed.fetch_add(expected, Ordering::Relaxed);
                    }
                }
            }
        }
        Err(error) => {
            tracing::error!(
                error = %error,
                batch_size = batch_len,
                "bulk delete request failed; falling back to single-file deletes"
            );

            for uuid in uuids {
                delete_single_file_fallback(uuid, sfs, mappings, destination_prefix, counters)
                    .await;
            }
        }
    }

    let previous = counters.processed.fetch_add(batch_len, Ordering::Relaxed);
    let current = previous + batch_len;
    if current / PROGRESS_INTERVAL > previous / PROGRESS_INTERVAL || current >= total_uuids {
        on_progress(CleanupProgress {
            processed: current,
            total: total_uuids,
            sfs_deleted: counters.sfs_deleted.load(Ordering::Relaxed),
            sfs_already_deleted: counters.sfs_already_deleted.load(Ordering::Relaxed),
            sfs_failed: counters.sfs_failed.load(Ordering::Relaxed),
        });
    }
}

async fn delete_single_file_fallback<S, M>(
    uuid: Uuid,
    sfs: &S,
    mappings: &M,
    destination_prefix: &str,
    counters: &DeletionCounters,
) where
    S: SfsDeleter,
    M: MappingStore,
{
    match sfs.delete_one(uuid).await {
        SfsItemOutcome::Deleted => {
            counters.sfs_deleted.fetch_add(1, Ordering::Relaxed);
        }
        SfsItemOutcome::AlreadyDeleted => {
            counters.sfs_already_deleted.fetch_add(1, Ordering::Relaxed);
            return;
        }
        SfsItemOutcome::Failed(reason) => {
            tracing::error!(
                file_id = %uuid,
                reason = %reason,
                "failed to delete file from SFS in fallback path"
            );
            counters.sfs_failed.fetch_add(1, Ordering::Relaxed);
            return;
        }
    }

    // Delete PostgreSQL mapping ONLY when the file was deleted from SFS.
    let destination_url = format!("{destination_prefix}{}", uuid.hyphenated());
    match mappings.delete_mapping(&destination_url).await {
        Ok(deleted_rows) => {
            let deleted_usize = usize::try_from(deleted_rows).unwrap_or(usize::MAX);
            counters
                .db_deleted
                .fetch_add(deleted_usize, Ordering::Relaxed);
            if deleted_usize == 0 {
                counters.db_failed.fetch_add(1, Ordering::Relaxed);
            }
        }
        Err(error) => {
            tracing::error!(
                file_id = %uuid,
                error = %error,
                "failed to delete email_sfs_mappings row in fallback path"
            );
            counters.db_failed.fetch_add(1, Ordering::Relaxed);
        }
    }
}
