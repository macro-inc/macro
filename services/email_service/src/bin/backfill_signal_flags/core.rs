mod target;
#[cfg(test)]
mod test;

use std::future::Future;

use futures::stream::{self, StreamExt};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    BackfillMode, Concurrency, ConfigError, SslMode, TargetRefusal, UserSelection,
    UserSelectionError, ValidatedPostgresTarget, deduplicate_macro_ids, parse_concurrency,
    parse_postgres_url, resolve_concurrency, resolve_user_selection, validate_ambient_environment,
    validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{MAX_CONCURRENCY, same_environment};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    DiscrepanciesFound,
    Refused,
}

/// Counts returned by a `FullRecompute` pass on a single email link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FullRecomputeResult {
    pub(crate) cleared_threads: u64,
    pub(crate) flagged_threads: u64,
}

/// Narrow outbound port for reading email links and verifying/updating `email_threads.is_signal`.
pub(crate) trait SignalBackfillStore: Send + Sync {
    fn list_all_macro_ids(
        &self,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Report>> + Send;

    fn list_links_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn verify_link(&self, link_id: Uuid) -> impl Future<Output = Result<u64, Report>> + Send;

    fn set_true_only_link(&self, link_id: Uuid)
    -> impl Future<Output = Result<u64, Report>> + Send;

    fn full_recompute_link(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<FullRecomputeResult, Report>> + Send;
}

/// Metadata identifying the signal-flag backfill run included in the structured report.
#[derive(Clone, Debug)]
pub(crate) struct BackfillRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) concurrency: Concurrency,
    pub(crate) fail_on_stale: bool,
}

/// Per-user execution status recorded in the structured report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum UserStatus {
    Ok,
    NoLinks,
    Failed,
}

impl UserStatus {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NoLinks => "no-links",
            Self::Failed => "failed",
        }
    }
}

/// Counters collected while processing a single user's email links.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct UserStats {
    pub(crate) links_processed: usize,
    pub(crate) mismatched_threads: u64,
    pub(crate) cleared_threads: u64,
    pub(crate) flagged_threads: u64,
}

/// Per-user result recorded in the structured report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct UserResult {
    pub(crate) macro_id: MacroUserIdStr<'static>,
    pub(crate) status: UserStatus,
    pub(crate) links_processed: usize,
    pub(crate) mismatched_threads: u64,
    pub(crate) cleared_threads: u64,
    pub(crate) flagged_threads: u64,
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
    pub(crate) total_users: usize,
    pub(crate) succeeded_users: usize,
    pub(crate) users_without_links: usize,
    pub(crate) failed_users: usize,
    pub(crate) total_links: usize,
    pub(crate) total_mismatched_threads: u64,
    pub(crate) total_cleared_threads: u64,
    pub(crate) total_flagged_threads: u64,
    pub(crate) results: Vec<UserResult>,
}

impl BackfillReport {
    /// Aggregate raw per-user backfill results into summary counts.
    pub(crate) fn from_results(
        request: BackfillRequest,
        raw_results: Vec<(MacroUserIdStr<'static>, Result<UserStats, Report>)>,
    ) -> Self {
        let total_users = raw_results.len();
        let mut succeeded_users = 0usize;
        let mut users_without_links = 0usize;
        let mut failed_users = 0usize;
        let mut total_links = 0usize;
        let mut total_mismatched_threads = 0u64;
        let mut total_cleared_threads = 0u64;
        let mut total_flagged_threads = 0u64;
        let mut results = Vec::with_capacity(total_users);

        for (macro_id, result) in raw_results {
            match result {
                Ok(stats) => {
                    succeeded_users += 1;
                    let status = if stats.links_processed == 0 {
                        users_without_links += 1;
                        UserStatus::NoLinks
                    } else {
                        UserStatus::Ok
                    };
                    total_links += stats.links_processed;
                    total_mismatched_threads += stats.mismatched_threads;
                    total_cleared_threads += stats.cleared_threads;
                    total_flagged_threads += stats.flagged_threads;

                    results.push(UserResult {
                        macro_id,
                        status,
                        links_processed: stats.links_processed,
                        mismatched_threads: stats.mismatched_threads,
                        cleared_threads: stats.cleared_threads,
                        flagged_threads: stats.flagged_threads,
                        error: None,
                    });
                }
                Err(error) => {
                    failed_users += 1;
                    results.push(UserResult {
                        macro_id,
                        status: UserStatus::Failed,
                        links_processed: 0,
                        mismatched_threads: 0,
                        cleared_threads: 0,
                        flagged_threads: 0,
                        error: Some(error.format_current_context().to_string()),
                    });
                }
            }
        }

        Self {
            environment: request.environment,
            mode: request.mode,
            database: request.database,
            concurrency: request.concurrency.get(),
            fail_on_stale: request.fail_on_stale,
            total_users,
            succeeded_users,
            users_without_links,
            failed_users,
            total_links,
            total_mismatched_threads,
            total_cleared_threads,
            total_flagged_threads,
            results,
        }
    }

    /// Map aggregate report counts to a process-level outcome.
    pub(crate) fn outcome(&self) -> Outcome {
        if self.failed_users > 0 {
            return Outcome::PartialFailure;
        }

        if self.fail_on_stale
            && self.mode == BackfillMode::Verify
            && self.total_mismatched_threads > 0
        {
            return Outcome::DiscrepanciesFound;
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
    serializer.serialize_str(mode.label())
}

/// Run the signal-flag backfill use case through the narrow store port.
///
/// Logs and spans never record raw macro IDs or email addresses.
#[tracing::instrument(
    name = "email.backfill_signal_flags",
    skip_all,
    fields(
        environment = %request.environment,
        mode = request.mode.label(),
        concurrency = request.concurrency.get(),
        users = tracing::field::Empty,
        failed_users = tracing::field::Empty
    ),
    err
)]
pub(crate) async fn execute_backfill<S: SignalBackfillStore>(
    store: &S,
    request: BackfillRequest,
    selection: UserSelection,
) -> Result<BackfillReport, Report> {
    let macro_ids = match selection {
        UserSelection::All => deduplicate_macro_ids(store.list_all_macro_ids().await?),
        UserSelection::Ids(ids) => ids,
    };
    tracing::Span::current().record("users", macro_ids.len());

    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        users = macro_ids.len(),
        concurrency = request.concurrency.get(),
        mode = request.mode.label(),
        "signal flag backfill starting"
    );

    let mode = request.mode;
    let mut indexed_results: Vec<(usize, MacroUserIdStr<'static>, Result<UserStats, Report>)> =
        stream::iter(macro_ids.into_iter().enumerate())
            .map(|(index, macro_id)| async move {
                let result = process_user(store, &macro_id, mode).await;
                (index, macro_id, result)
            })
            .buffer_unordered(request.concurrency.get())
            .collect()
            .await;

    indexed_results.sort_by_key(|(index, _, _)| *index);
    let raw_results = indexed_results
        .into_iter()
        .map(|(_, macro_id, result)| (macro_id, result))
        .collect();

    let report = BackfillReport::from_results(request, raw_results);
    tracing::Span::current().record("failed_users", report.failed_users);

    tracing::info!(
        environment = %report.environment,
        mode = report.mode.label(),
        users = report.total_users,
        links = report.total_links,
        mismatched_threads = report.total_mismatched_threads,
        cleared_threads = report.total_cleared_threads,
        flagged_threads = report.total_flagged_threads,
        failed_users = report.failed_users,
        "signal flag backfill finished"
    );

    Ok(report)
}

#[tracing::instrument(
    name = "email.backfill_signal_flags.user",
    skip_all,
    fields(
        mode = mode.label(),
        links_processed = tracing::field::Empty,
        mismatched_threads = tracing::field::Empty,
        cleared_threads = tracing::field::Empty,
        flagged_threads = tracing::field::Empty
    ),
    err
)]
async fn process_user<S: SignalBackfillStore>(
    store: &S,
    macro_id: &MacroUserIdStr<'_>,
    mode: BackfillMode,
) -> Result<UserStats, Report> {
    let link_ids = store.list_links_for_macro_id(macro_id).await?;
    let mut stats = UserStats::default();

    for link_id in link_ids {
        let mut link_mismatched = 0u64;
        let mut link_cleared = 0u64;
        let mut link_flagged = 0u64;

        match mode {
            BackfillMode::Verify => {
                link_mismatched = store.verify_link(link_id).await?;
            }
            BackfillMode::SetTrueOnly => {
                link_flagged = store.set_true_only_link(link_id).await?;
            }
            BackfillMode::FullRecompute => {
                let recompute = store.full_recompute_link(link_id).await?;
                link_cleared = recompute.cleared_threads;
                link_flagged = recompute.flagged_threads;
            }
        }

        stats.links_processed += 1;
        stats.mismatched_threads += link_mismatched;
        stats.cleared_threads += link_cleared;
        stats.flagged_threads += link_flagged;

        tracing::info!(
            link_id = %link_id,
            mode = mode.label(),
            mismatched_threads = link_mismatched,
            cleared_threads = link_cleared,
            flagged_threads = link_flagged,
            "link processed"
        );
    }

    let span = tracing::Span::current();
    span.record("links_processed", stats.links_processed);
    span.record("mismatched_threads", stats.mismatched_threads);
    span.record("cleared_threads", stats.cleared_threads);
    span.record("flagged_threads", stats.flagged_threads);

    Ok(stats)
}
