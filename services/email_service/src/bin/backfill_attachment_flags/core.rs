mod target;
#[cfg(test)]
mod test;

use std::future::Future;
use std::time::Duration;

use futures::stream::{self, StreamExt};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    BackfillMode, BackfillScope, BlockNumber, BlockPassConfig, BlocksPerBatch, CliScopeInputs,
    Concurrency, ConfigError, EnvScopeInputs, ScopeError, SslMode, TargetRefusal,
    ValidatedPostgresTarget, parse_block_number, parse_blocks_per_batch, parse_concurrency,
    parse_postgres_url, resolve_backfill_scope, resolve_concurrency, validate_ambient_environment,
    validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{
    DEFAULT_BLOCKS_PER_BATCH, DEFAULT_CONCURRENCY, DEFAULT_PAUSE_MS, MAX_BLOCKS_PER_BATCH,
    MAX_CONCURRENCY, same_environment,
};

/// Tries of one heap-block range before stopping the pass at that block.
pub(crate) const BATCH_TRIES: u32 = 5;

/// Heap-block batches between progress log lines.
const PROGRESS_EVERY: u64 = 20;

/// Largest mailbox the canary `--macro-id` pass handles in one statement; larger
/// mailboxes must use the heap-block pass (`--all-blocks`) to avoid long row locks.
pub(crate) const MAILBOX_MAX_THREADS: i64 = 20_000;

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    Refused,
}

/// Outcome of scanning or flagging a single email link in the canary user pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LinkBackfillOutcome {
    /// Threads missing flags (dry-run) or updated (execute).
    Count(u64),
    /// Link exceeds `MAILBOX_MAX_THREADS` and must be handled by the heap-block pass.
    TooManyThreads,
}

/// Counts returned by one heap-block execute batch over `email_attachments`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BlockBatchCounts {
    /// Threads in the block range missing at least one attachment-kind flag.
    pub(crate) missing: u64,
    /// Threads updated by this batch; the remainder were skipped as locked.
    pub(crate) flagged: u64,
}

/// Typed batch error allowing `core` to split statement timeouts without depending on `sqlx`.
#[derive(Debug)]
pub(crate) enum BlockBatchError {
    /// Statement exceeded `statement_timeout` (PostgreSQL SQLSTATE `57014`).
    StatementTimeout(Report),
    /// Transient database/connection/lock failure eligible for exponential-backoff retry.
    Retryable(Report),
}

impl BlockBatchError {
    fn into_report(self) -> Report {
        match self {
            Self::StatementTimeout(err) | Self::Retryable(err) => err,
        }
    }
}

/// Narrow outbound port for both the user-canary pass and heap-block table pass.
pub(crate) trait AttachmentFlagBackfillStore: Send + Sync {
    fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn count_unflagged_link_attachment_threads(
        &self,
        link_id: Uuid,
        max_threads: i64,
    ) -> impl Future<Output = Result<LinkBackfillOutcome, Report>> + Send;

    fn flag_link_attachment_threads(
        &self,
        link_id: Uuid,
        max_threads: i64,
    ) -> impl Future<Output = Result<LinkBackfillOutcome, Report>> + Send;

    fn email_attachments_block_count(
        &self,
    ) -> impl Future<Output = Result<BlockNumber, Report>> + Send;

    fn count_unflagged_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> impl Future<Output = Result<u64, BlockBatchError>> + Send;

    fn flag_attachment_threads_in_blocks(
        &self,
        first_block: BlockNumber,
        end_block: BlockNumber,
    ) -> impl Future<Output = Result<BlockBatchCounts, BlockBatchError>> + Send;

    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send;
}

/// Metadata identifying the attachment flag backfill run included in the structured report.
#[derive(Clone, Debug)]
pub(crate) struct BackfillRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) concurrency: Concurrency,
}

/// Per-user execution outcome recorded in the structured report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UserStatus {
    Ok,
    NoLinks,
    Failed,
}

impl UserStatus {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NoLinks => "no-links",
            Self::Failed => "failed",
        }
    }
}

/// Per-user result recorded in the structured report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct UserResult {
    pub(crate) macro_id: MacroUserIdStr<'static>,
    pub(crate) status: UserStatus,
    pub(crate) links_found: usize,
    pub(crate) links_processed: usize,
    pub(crate) unflagged_threads: u64,
    pub(crate) flagged_threads: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Summary for the canary `--macro-id` pass.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct UserPassReport {
    pub(crate) total_users: usize,
    pub(crate) succeeded_users: usize,
    pub(crate) no_link_users: usize,
    pub(crate) failed_users: usize,
    pub(crate) total_links: usize,
    pub(crate) total_unflagged_threads: u64,
    pub(crate) total_flagged_threads: u64,
    pub(crate) results: Vec<UserResult>,
}

impl UserPassReport {
    pub(crate) fn from_results(results: Vec<UserResult>) -> Self {
        let total_users = results.len();
        let mut succeeded_users = 0usize;
        let mut no_link_users = 0usize;
        let mut failed_users = 0usize;
        let mut total_links = 0usize;
        let mut total_unflagged_threads = 0u64;
        let mut total_flagged_threads = 0u64;

        for item in &results {
            match item.status {
                UserStatus::Ok => succeeded_users += 1,
                UserStatus::NoLinks => {
                    succeeded_users += 1;
                    no_link_users += 1;
                }
                UserStatus::Failed => failed_users += 1,
            }

            total_links += item.links_processed;
            total_unflagged_threads += item.unflagged_threads;
            total_flagged_threads += item.flagged_threads;
        }

        Self {
            total_users,
            succeeded_users,
            no_link_users,
            failed_users,
            total_links,
            total_unflagged_threads,
            total_flagged_threads,
            results,
        }
    }
}

/// Summary for the heap-block table pass over `email_attachments`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct BlockPassReport {
    pub(crate) table_blocks: i64,
    pub(crate) start_block: i64,
    pub(crate) end_block: i64,
    pub(crate) blocks_per_batch: usize,
    pub(crate) pause_ms: u64,
    pub(crate) batches_completed: u64,
    pub(crate) timeout_splits: u64,
    pub(crate) unflagged_thread_updates: u64,
    pub(crate) flagged_thread_updates: u64,
    pub(crate) skipped_locked_updates: u64,
    pub(crate) completed: bool,
    pub(crate) reached_table_end: bool,
    pub(crate) next_start_block: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Pass-specific report payload flattened into [`BackfillReport`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "pass", rename_all = "kebab-case")]
pub(crate) enum PassReport {
    Users(UserPassReport),
    Blocks(BlockPassReport),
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
    #[serde(flatten)]
    pub(crate) pass: PassReport,
}

impl BackfillReport {
    /// Map aggregate report counts to a process-level outcome.
    pub(crate) fn outcome(&self) -> Outcome {
        match &self.pass {
            PassReport::Users(users) => {
                if users.failed_users > 0 {
                    Outcome::PartialFailure
                } else {
                    Outcome::Success
                }
            }
            PassReport::Blocks(blocks) => {
                if blocks.completed {
                    Outcome::Success
                } else if blocks.batches_completed > 0 {
                    Outcome::PartialFailure
                } else {
                    Outcome::OperationalFailure
                }
            }
        }
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

fn serialize_mode<S: Serializer>(mode: &BackfillMode, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(mode.label())
}

/// Run the attachment flag backfill use case through the narrow store port.
pub(crate) async fn execute_backfill<S: AttachmentFlagBackfillStore>(
    store: &S,
    request: BackfillRequest,
    scope: BackfillScope,
) -> Result<BackfillReport, Report> {
    match scope {
        BackfillScope::Users(ids) => execute_user_pass(store, request, ids).await,
        BackfillScope::Blocks(config) => execute_block_pass(store, request, config).await,
    }
}

#[tracing::instrument(
    name = "email.backfill_attachment_flags.users",
    skip(store, request, macro_ids),
    fields(users = macro_ids.len())
)]
async fn execute_user_pass<S: AttachmentFlagBackfillStore>(
    store: &S,
    request: BackfillRequest,
    macro_ids: Vec<MacroUserIdStr<'static>>,
) -> Result<BackfillReport, Report> {
    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        users = macro_ids.len(),
        concurrency = request.concurrency.get(),
        mode = request.mode.label(),
        "attachment flag canary user pass starting"
    );

    let mode = request.mode;
    let mut indexed_results: Vec<(usize, UserResult)> = stream::iter(
        macro_ids.into_iter().enumerate(),
    )
    .map(|(index, macro_id)| async move { (index, process_user(store, macro_id, mode).await) })
    .buffer_unordered(request.concurrency.get())
    .collect()
    .await;

    indexed_results.sort_by_key(|(index, _)| *index);
    let results = indexed_results.into_iter().map(|(_, item)| item).collect();
    let user_report = UserPassReport::from_results(results);

    tracing::info!(
        environment = %request.environment,
        mode = request.mode.label(),
        users = user_report.total_users,
        links = user_report.total_links,
        unflagged_threads = user_report.total_unflagged_threads,
        flagged_threads = user_report.total_flagged_threads,
        failures = user_report.failed_users,
        "attachment flag canary user pass finished"
    );

    Ok(BackfillReport {
        environment: request.environment,
        mode: request.mode,
        database: request.database,
        concurrency: request.concurrency.get(),
        pass: PassReport::Users(user_report),
    })
}

/// Process every email link owned by a single user without ever logging raw macro IDs or emails.
#[tracing::instrument(
    name = "email.backfill_attachment_flags.user",
    skip(store, macro_id),
    fields(links_found, links_processed, unflagged_threads, flagged_threads)
)]
async fn process_user<S: AttachmentFlagBackfillStore>(
    store: &S,
    macro_id: MacroUserIdStr<'static>,
    mode: BackfillMode,
) -> UserResult {
    let mut link_ids = match store.list_link_ids_for_macro_id(&macro_id).await {
        Ok(ids) => ids,
        Err(error) => {
            tracing::warn!(
                error = %error.format_current_context(),
                "failed to list email links for user"
            );
            return UserResult {
                macro_id,
                status: UserStatus::Failed,
                links_found: 0,
                links_processed: 0,
                unflagged_threads: 0,
                flagged_threads: 0,
                error: Some(error.format_current_context().to_string()),
            };
        }
    };

    link_ids.sort();
    let links_found = link_ids.len();

    if link_ids.is_empty() {
        let span = tracing::Span::current();
        span.record("links_found", 0usize);
        span.record("links_processed", 0usize);
        span.record("unflagged_threads", 0u64);
        span.record("flagged_threads", 0u64);
        tracing::info!("no email links found for user");
        return UserResult {
            macro_id,
            status: UserStatus::NoLinks,
            links_found: 0,
            links_processed: 0,
            unflagged_threads: 0,
            flagged_threads: 0,
            error: None,
        };
    }

    let mut links_processed = 0usize;
    let mut unflagged_threads = 0u64;
    let mut flagged_threads = 0u64;

    for link_id in link_ids {
        let outcome = match mode {
            BackfillMode::DryRun => {
                store
                    .count_unflagged_link_attachment_threads(link_id, MAILBOX_MAX_THREADS)
                    .await
            }
            BackfillMode::Execute => {
                store
                    .flag_link_attachment_threads(link_id, MAILBOX_MAX_THREADS)
                    .await
            }
        };

        let step = match outcome {
            Ok(LinkBackfillOutcome::Count(count)) => match mode {
                BackfillMode::DryRun => Ok((count, 0u64)),
                BackfillMode::Execute => Ok((count, count)),
            },
            Ok(LinkBackfillOutcome::TooManyThreads) => Err(format!(
                "link {link_id} has more than {MAILBOX_MAX_THREADS} threads; flag it with the heap-block pass (--all-blocks)"
            )),
            Err(error) => Err(error.format_current_context().to_string()),
        };

        match step {
            Ok((unflagged, flagged)) => {
                links_processed += 1;
                unflagged_threads += unflagged;
                flagged_threads += flagged;
                tracing::info!(
                    %link_id,
                    unflagged_threads = unflagged,
                    flagged_threads = flagged,
                    "link processed"
                );
            }
            Err(error_message) => {
                let span = tracing::Span::current();
                span.record("links_found", links_found);
                span.record("links_processed", links_processed);
                span.record("unflagged_threads", unflagged_threads);
                span.record("flagged_threads", flagged_threads);
                tracing::warn!(%link_id, error = %error_message, "link failed");
                return UserResult {
                    macro_id,
                    status: UserStatus::Failed,
                    links_found,
                    links_processed,
                    unflagged_threads,
                    flagged_threads,
                    error: Some(error_message),
                };
            }
        }
    }

    let span = tracing::Span::current();
    span.record("links_found", links_found);
    span.record("links_processed", links_processed);
    span.record("unflagged_threads", unflagged_threads);
    span.record("flagged_threads", flagged_threads);
    tracing::info!(
        links_processed,
        unflagged_threads,
        flagged_threads,
        "user done"
    );

    UserResult {
        macro_id,
        status: UserStatus::Ok,
        links_found,
        links_processed,
        unflagged_threads,
        flagged_threads,
        error: None,
    }
}

#[tracing::instrument(
    name = "email.backfill_attachment_flags.blocks",
    skip(store, request, config),
    fields(
        start_block = config.start_block.get(),
        blocks_per_batch = config.blocks_per_batch.get(),
        table_blocks,
        end_block
    ),
    err
)]
async fn execute_block_pass<S: AttachmentFlagBackfillStore>(
    store: &S,
    request: BackfillRequest,
    config: BlockPassConfig,
) -> Result<BackfillReport, Report> {
    let table_end = store.email_attachments_block_count().await?;
    let end = config
        .end_block
        .map_or(table_end, |configured| configured.min(table_end));

    let span = tracing::Span::current();
    span.record("table_blocks", table_end.get());
    span.record("end_block", end.get());

    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        mode = request.mode.label(),
        start_block = config.start_block.get(),
        end_block = end.get(),
        table_blocks = table_end.get(),
        blocks_per_batch = config.blocks_per_batch.get(),
        pause_ms = config.pause.as_millis(),
        "attachment flag heap-block pass starting"
    );

    let mut unflagged_thread_updates = 0u64;
    let mut flagged_thread_updates = 0u64;
    let mut skipped_locked_updates = 0u64;
    let mut batches_completed = 0u64;
    let mut timeout_splits = 0u64;
    let mut first = config.start_block;
    let mut stopped_error: Option<String> = None;

    while first < end {
        let next = first.saturating_add_batch(config.blocks_per_batch).min(end);
        match run_batch(store, request.mode, first, next).await {
            Ok((batch, splits)) => {
                unflagged_thread_updates += batch.missing;
                flagged_thread_updates += batch.flagged;
                if request.mode == BackfillMode::Execute {
                    skipped_locked_updates += batch.missing.saturating_sub(batch.flagged);
                }
                timeout_splits += splits;
                first = next;
                batches_completed += 1;

                if batches_completed.is_multiple_of(PROGRESS_EVERY) || first >= end {
                    tracing::info!(
                        block = first.get(),
                        end = end.get(),
                        unflagged_thread_updates,
                        flagged_thread_updates,
                        skipped_locked_updates,
                        next_start_block = first.get(),
                        "heap-block pass progress"
                    );
                }

                if first < end && !config.pause.is_zero() {
                    store.sleep(config.pause).await;
                }
            }
            Err(error) => {
                let message = error.format_current_context().to_string();
                tracing::warn!(
                    next_start_block = first.get(),
                    error = %message,
                    "heap-block pass stopped; resume with --start-block"
                );
                stopped_error = Some(message);
                break;
            }
        }
    }

    let completed = stopped_error.is_none();
    let reached_table_end = completed && end >= table_end;
    let pause_ms = u64::try_from(config.pause.as_millis()).unwrap_or(u64::MAX);

    tracing::info!(
        environment = %request.environment,
        mode = request.mode.label(),
        batches_completed,
        timeout_splits,
        unflagged_thread_updates,
        flagged_thread_updates,
        skipped_locked_updates,
        completed,
        reached_table_end,
        next_start_block = first.get(),
        "attachment flag heap-block pass finished"
    );

    Ok(BackfillReport {
        environment: request.environment,
        mode: request.mode,
        database: request.database,
        concurrency: request.concurrency.get(),
        pass: PassReport::Blocks(BlockPassReport {
            table_blocks: table_end.get(),
            start_block: config.start_block.get(),
            end_block: end.get(),
            blocks_per_batch: config.blocks_per_batch.get(),
            pause_ms,
            batches_completed,
            timeout_splits,
            unflagged_thread_updates,
            flagged_thread_updates,
            skipped_locked_updates,
            completed,
            reached_table_end,
            next_start_block: first.get(),
            error: stopped_error,
        }),
    })
}

/// Run one batch of heap blocks, halving whenever a range hits `statement_timeout`,
/// down to a single block.
async fn run_batch<S: AttachmentFlagBackfillStore>(
    store: &S,
    mode: BackfillMode,
    first_block: BlockNumber,
    end_block: BlockNumber,
) -> Result<(BlockBatchCounts, u64), Report> {
    let mut total = BlockBatchCounts::default();
    let mut splits = 0u64;
    let mut ranges = vec![(first_block, end_block)];

    while let Some((first, end)) = ranges.pop() {
        match run_range(store, mode, first, end).await {
            Ok(batch) => {
                total.missing += batch.missing;
                total.flagged += batch.flagged;
            }
            Err(BlockBatchError::StatementTimeout(_)) if end.get() - first.get() > 1 => {
                let middle = first.midpoint(end);
                splits += 1;
                tracing::warn!(
                    first = first.get(),
                    end = end.get(),
                    middle = middle.get(),
                    "block range timed out; splitting batch"
                );
                ranges.push((middle, end));
                ranges.push((first, middle));
            }
            Err(error) => return Err(error.into_report()),
        }
    }

    Ok((total, splits))
}

/// Run one block range, retrying transient non-timeout failures with exponential backoff.
async fn run_range<S: AttachmentFlagBackfillStore>(
    store: &S,
    mode: BackfillMode,
    first_block: BlockNumber,
    end_block: BlockNumber,
) -> Result<BlockBatchCounts, BlockBatchError> {
    let mut tries = 1u32;

    loop {
        let result = match mode {
            BackfillMode::DryRun => store
                .count_unflagged_attachment_threads_in_blocks(first_block, end_block)
                .await
                .map(|missing| BlockBatchCounts {
                    missing,
                    flagged: 0,
                }),
            BackfillMode::Execute => {
                store
                    .flag_attachment_threads_in_blocks(first_block, end_block)
                    .await
            }
        };

        match result {
            Ok(batch) => return Ok(batch),
            Err(BlockBatchError::Retryable(error)) if tries < BATCH_TRIES => {
                let wait = Duration::from_secs(1u64 << tries);
                tracing::warn!(
                    first = first_block.get(),
                    end = end_block.get(),
                    attempt = tries,
                    wait_secs = wait.as_secs(),
                    error = %error.format_current_context(),
                    "block range failed; retrying"
                );
                store.sleep(wait).await;
                tries += 1;
            }
            Err(error) => return Err(error),
        }
    }
}
