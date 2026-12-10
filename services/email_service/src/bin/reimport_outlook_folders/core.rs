mod target;
#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::future::Future;

use email_core::mailbox::reimport::{LinkOutcome, ReimportMode};
use macro_env::Environment;
use rootcause::Report;
use serde::{Serialize, Serializer};
use uuid::Uuid;

pub(crate) use target::{
    Concurrency, ConfigError, LinkSelection, LinkSelectionError, SslMode, TargetRefusal,
    ValidatedPostgresTarget, parse_concurrency, parse_postgres_url, resolve_concurrency,
    resolve_link_selection, validate_ambient_environment, validate_process_overrides,
};
#[cfg(test)]
pub(crate) use target::{MAX_CONCURRENCY, same_environment};

/// Process-level outcome mapped exhaustively to an exit status.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Success,
    PartialFailure,
    OperationalFailure,
    Refused,
}

/// Outbound port for listing Outlook links and running folder re-import.
pub(crate) trait OutlookReimportRunner: Send + Sync {
    fn resolve_links(
        &self,
        requested: Option<Vec<Uuid>>,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    fn run_reimport(
        &self,
        links: Vec<Uuid>,
        concurrency: Concurrency,
        mode: ReimportMode,
    ) -> impl Future<Output = Vec<(Uuid, Result<LinkOutcome, Report>)>> + Send;
}

/// Metadata identifying the re-import run included in the structured report.
#[derive(Clone, Debug)]
pub(crate) struct ReimportRequest {
    pub(crate) environment: Environment,
    pub(crate) mode: ReimportMode,
    pub(crate) database: String,
    pub(crate) concurrency: Concurrency,
}

/// Per-link result recorded in the structured report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LinkResult {
    pub(crate) link_id: Uuid,
    pub(crate) outcome: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
}

/// Structured report written to stdout (human text or single-line JSON).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ReimportReport {
    #[serde(serialize_with = "serialize_environment")]
    pub(crate) environment: Environment,
    #[serde(serialize_with = "serialize_mode")]
    pub(crate) mode: ReimportMode,
    pub(crate) database: String,
    pub(crate) concurrency: usize,
    pub(crate) total_links: usize,
    pub(crate) outcomes: BTreeMap<&'static str, usize>,
    pub(crate) interrupted: usize,
    pub(crate) failures: Vec<Uuid>,
    pub(crate) results: Vec<LinkResult>,
}

impl ReimportReport {
    /// Aggregate raw per-link re-import results into summary counts and outcomes.
    pub(crate) fn from_results(
        request: ReimportRequest,
        raw_results: Vec<(Uuid, Result<LinkOutcome, Report>)>,
    ) -> Self {
        let total_links = raw_results.len();
        let mut outcomes: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut interrupted = 0usize;
        let mut failures = Vec::new();
        let mut results = Vec::with_capacity(total_links);

        for (link_id, result) in raw_results {
            match result {
                Ok(outcome) => {
                    let label: &'static str = outcome.into();
                    *outcomes.entry(label).or_default() += 1;
                    if outcome == LinkOutcome::Interrupted {
                        interrupted += 1;
                    }
                    results.push(LinkResult {
                        link_id,
                        outcome: label,
                        error: None,
                    });
                }
                Err(error) => {
                    failures.push(link_id);
                    results.push(LinkResult {
                        link_id,
                        outcome: "failed",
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
            total_links,
            outcomes,
            interrupted,
            failures,
            results,
        }
    }

    /// Preserve legacy exit semantics: database/per-link failures fail the run (exit 1);
    /// `LinkOutcome::Interrupted` is tracked and logged without failing the run.
    pub(crate) fn outcome(&self) -> Outcome {
        if self.failures.is_empty() {
            Outcome::Success
        } else {
            Outcome::PartialFailure
        }
    }
}

fn serialize_environment<S: Serializer>(
    environment: &Environment,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&environment.to_string())
}

fn serialize_mode<S: Serializer>(mode: &ReimportMode, serializer: S) -> Result<S::Ok, S::Error> {
    let label = match mode {
        ReimportMode::Verify => "dry-run",
        ReimportMode::Apply => "execute",
    };
    serializer.serialize_str(label)
}

/// Execute the Outlook folder re-import use case through the narrow runner port.
pub(crate) async fn execute_reimport<R: OutlookReimportRunner>(
    runner: &R,
    request: ReimportRequest,
    selection: LinkSelection,
) -> Result<ReimportReport, Report> {
    let links = runner.resolve_links(selection.into_requested()).await?;

    tracing::info!(
        environment = %request.environment,
        database = %request.database,
        links = links.len(),
        concurrency = request.concurrency.get(),
        mode = ?request.mode,
        "outlook folder reimport starting"
    );

    let raw_results = runner
        .run_reimport(links, request.concurrency, request.mode)
        .await;
    let report = ReimportReport::from_results(request, raw_results);

    tracing::info!(
        environment = %report.environment,
        outcomes = ?report.outcomes,
        failures = report.failures.len(),
        interrupted = report.interrupted,
        "outlook folder reimport finished"
    );

    Ok(report)
}
