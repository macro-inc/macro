//! Moves a switched Status catalog's tasks to the catalog's copies.
//!
//! A catalog's first edit of a built-in Status queues a
//! `status_catalog_repoints` row and notifies [`REPOINT_CHANNEL`] on commit.
//! This task runs due jobs on each notification, and on a sweep that covers
//! notifications sent while it was not listening and retries that came due.

use std::time::Duration;

use opentelemetry::propagation::Extractor;
use opentelemetry::trace::TraceContextExt as _;
use properties_core::status_repoints::{
    RepointOwner, StatusRepointRepository, StatusRepointService,
};
use properties_outbound::status_catalogs::REPOINT_CHANNEL;
use sqlx::PgPool;
use tokio::time::MissedTickBehavior;
use tokio_util::sync::CancellationToken;
use tracing::Instrument as _;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

const SWEEP_INTERVAL: Duration = Duration::from_secs(60);

/// Run due repoints until the service begins shutdown.
pub(crate) async fn run<R: StatusRepointRepository>(
    service: StatusRepointService<R>,
    pool: PgPool,
    cancellation: CancellationToken,
) {
    let Some(mut listener) = listen(&pool, &cancellation).await else {
        return;
    };
    let mut sweep = tokio::time::interval(SWEEP_INTERVAL);
    sweep.set_missed_tick_behavior(MissedTickBehavior::Skip);

    loop {
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            _ = sweep.tick() => {}
            notification = listener.recv() => {
                let _ = notification.inspect_err(|error| {
                    tracing::warn!(error = ?error, "status repoint listener reconnecting");
                });
            }
        }

        // Each batch commits before the next starts, so stopping mid-job is
        // safe; its claim expires and the rest moves on a later run.
        tokio::select! {
            biased;
            _ = cancellation.cancelled() => return,
            _ = drain(&service) => {}
        }
    }
}

/// Runs jobs until none is due.
async fn drain<R: StatusRepointRepository>(service: &StatusRepointService<R>) {
    loop {
        let job = match service.claim().await {
            Ok(Some(job)) => job,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = ?error, "could not claim a status repoint");
                return;
            }
        };
        // Personal catalogs are keyed by user ids, which hold emails: only a
        // team's id is recorded.
        let (catalog, team_id) = match &job.owner {
            RepointOwner::User(_) => ("personal", None),
            RepointOwner::Team(team_id) => ("team", Some(team_id.to_string())),
        };
        let span = tracing::info_span!(
            "tasks.statuses.repoint",
            repoint_id = %job.id,
            catalog,
            team_id = team_id.as_deref(),
            attempt = job.attempt,
            tasks = tracing::field::Empty,
            moved = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        adopt(&span, job.trace_parent.as_deref());
        // A failed job is already released for a retry, and logged.
        let _ = service.run(&job).instrument(span).await;
    }
}

struct Traceparent<'a>(&'a str);

impl Extractor for Traceparent<'_> {
    fn get(&self, key: &str) -> Option<&str> {
        (key == "traceparent").then_some(self.0)
    }

    fn keys(&self) -> Vec<&str> {
        vec!["traceparent"]
    }
}

/// Make `span`, not yet entered, a child of the edit that queued the job.
/// Missing or malformed context leaves it a root.
fn adopt(span: &tracing::Span, traceparent: Option<&str>) {
    let Some(traceparent) = traceparent else {
        return;
    };
    let context = opentelemetry::global::get_text_map_propagator(|propagator| {
        propagator.extract_with_context(&opentelemetry::Context::new(), &Traceparent(traceparent))
    });
    if context.span().span_context().is_valid() {
        let _ = span.set_parent(context);
    }
}

/// Listen on [`REPOINT_CHANNEL`], retrying every 5 seconds until it works or
/// the service stops (`None`). `PgListener::recv` re-establishes a dropped
/// connection by itself.
async fn listen(
    pool: &PgPool,
    cancellation: &CancellationToken,
) -> Option<sqlx::postgres::PgListener> {
    loop {
        let listening = async {
            let mut listener = sqlx::postgres::PgListener::connect_with(pool).await?;
            listener.listen(REPOINT_CHANNEL).await?;
            Ok::<_, sqlx::Error>(listener)
        };
        let listened = tokio::select! {
            _ = cancellation.cancelled() => return None,
            listened = listening => listened,
        };
        match listened {
            Ok(listener) => return Some(listener),
            Err(error) => {
                tracing::warn!(error = %error, "status repoint listener will retry");
                tokio::select! {
                    _ = cancellation.cancelled() => return None,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => {}
                }
            }
        }
    }
}
