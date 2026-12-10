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
    UserSelectionError, ValidatedPostgresTarget, parse_concurrency, parse_postgres_url,
    resolve_concurrency, resolve_user_selection, validate_ambient_environment,
    validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{DEFAULT_CONCURRENCY, MAX_CONCURRENCY, same_environment};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    Refused,
}

/// Narrow outbound port for listing users, listing user links, and counting or flagging
/// calendar-attachment threads.
pub(crate) trait CalendarFlagBackfillStore: Send + Sync {
    fn list_all_macro_ids(
        &self,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Report>> + Send;

    fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn count_unflagged_calendar_threads(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<u64, Report>> + Send;

    fn flag_calendar_threads(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<u64, Report>> + Send;
}

/// Metadata identifying the calendar flag backfill run included in the structured report.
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
    pub(crate) fn as_str(self) -> &'static str {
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

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct BackfillReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    #[serde(serialize_with = "serialize_mode")]
    pub(crate) mode: BackfillMode,
    pub(crate) database: String,
    pub(crate) concurrency: usize,
    pub(crate) total_users: usize,
    pub(crate) succeeded_users: usize,
    pub(crate) no_link_users: usize,
    pub(crate) failed_users: usize,
    pub(crate) total_links: usize,
    pub(crate) total_unflagged_threads: u64,
    pub(crate) total_flagged_threads: u64,
    pub(crate) results: Vec<UserResult>,
}

impl BackfillReport {
    /// Aggregate per-user results into summary counts.
    pub(crate) fn from_results(request: BackfillRequest, results: Vec<UserResult>) -> Self {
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
            environment: request.environment,
            mode: request.mode,
            database: request.database,
            concurrency: request.concurrency.get(),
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

    /// Map aggregate report counts to a process-level outcome.
    pub(crate) fn outcome(&self) -> Outcome {
        if self.failed_users > 0 {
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

fn serialize_mode<S: Serializer>(mode: &BackfillMode, serializer: S) -> Result<S::Ok, S::Error> {
    let label = match mode {
        BackfillMode::DryRun => "dry-run",
        BackfillMode::Execute => "execute",
    };
    serializer.serialize_str(label)
}

/// Run the calendar flag backfill use case through the narrow store port.
#[tracing::instrument(
    name = "email.backfill_calendar_flags",
    skip(store, request, selection),
    fields(users),
    err
)]
pub(crate) async fn execute_backfill<S: CalendarFlagBackfillStore>(
    store: &S,
    request: BackfillRequest,
    selection: UserSelection,
) -> Result<BackfillReport, Report> {
    let macro_ids = match selection {
        UserSelection::Ids(ids) => ids,
        UserSelection::All => store.list_all_macro_ids().await?,
    };
    tracing::Span::current().record("users", macro_ids.len());

    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        users = macro_ids.len(),
        concurrency = request.concurrency.get(),
        mode = ?request.mode,
        "calendar flag backfill starting"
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
    let report = BackfillReport::from_results(request, results);

    tracing::info!(
        environment = %report.environment,
        mode = ?report.mode,
        users = report.total_users,
        links = report.total_links,
        unflagged_threads = report.total_unflagged_threads,
        flagged_threads = report.total_flagged_threads,
        failures = report.failed_users,
        "calendar flag backfill finished"
    );

    Ok(report)
}

/// Process every email link owned by a single user without ever logging raw macro IDs or emails.
#[tracing::instrument(
    name = "email.backfill_calendar_flags.user",
    skip(store, macro_id),
    fields(links_found, links_processed, unflagged_threads, flagged_threads)
)]
async fn process_user<S: CalendarFlagBackfillStore>(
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
        let step_result = match mode {
            BackfillMode::DryRun => store
                .count_unflagged_calendar_threads(link_id)
                .await
                .map(|count| (count, 0u64)),
            BackfillMode::Execute => store
                .flag_calendar_threads(link_id)
                .await
                .map(|flagged| (flagged, flagged)),
        };

        match step_result {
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
            Err(error) => {
                let span = tracing::Span::current();
                span.record("links_found", links_found);
                span.record("links_processed", links_processed);
                span.record("unflagged_threads", unflagged_threads);
                span.record("flagged_threads", flagged_threads);
                tracing::warn!(
                    %link_id,
                    error = %error.format_current_context(),
                    "link failed"
                );
                return UserResult {
                    macro_id,
                    status: UserStatus::Failed,
                    links_found,
                    links_processed,
                    unflagged_threads,
                    flagged_threads,
                    error: Some(error.format_current_context().to_string()),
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
