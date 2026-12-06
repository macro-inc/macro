//! Agents' status lines in `team_agent_activity`, and their changes from
//! every replica over one `LISTEN` connection per process.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use genai_telemetry::propagation as telemetry;
use tracing::field::Empty;

use team_agents_core::activity::{
    Activity, ActivityChange, ActivityChanges, ActivityEvent, ActivityKind as DomainActivityKind,
    ActivityLine, ActivityStore,
};

#[cfg(test)]
mod test;

/// The channel each changed line is sent on, as an [`ActivityChange`] in
/// JSON.
pub const ACTIVITY_CHANGED_CHANNEL: &str = "team_agent_activity_changed";

/// How long a failed listener waits before connecting again.
const RECONNECT_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

/// Errors from the activity store.
#[derive(Debug, thiserror::Error)]
pub enum PgActivityError {
    /// A query failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// A stored row doesn't parse; its value is not repeated.
    #[error("a stored activity row is malformed")]
    Malformed,
}

/// The stored `kind` text, as [`DomainActivityKind`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub(crate) enum ActivityKind {
    Working,
    Idle,
}

impl From<ActivityKind> for DomainActivityKind {
    fn from(kind: ActivityKind) -> Self {
        match kind {
            ActivityKind::Working => Self::Working,
            ActivityKind::Idle => Self::Idle,
        }
    }
}

/// Agents' lines in MacroDB.
#[derive(Clone)]
pub struct PgActivityStore {
    pool: PgPool,
}

impl PgActivityStore {
    /// Build the store on a pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn activity(
    line: String,
    kind: ActivityKind,
    at: DateTime<Utc>,
    listening_until: Option<DateTime<Utc>>,
) -> Result<Activity, PgActivityError> {
    Ok(Activity {
        line: ActivityLine::try_new(&line).map_err(|_| PgActivityError::Malformed)?,
        kind: kind.into(),
        at,
        listening_until,
    })
}

impl ActivityStore for PgActivityStore {
    type Err = PgActivityError;

    #[tracing::instrument(skip_all, err)]
    async fn write(
        &self,
        agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: DomainActivityKind,
        listening_until: Option<DateTime<Utc>>,
    ) -> Result<Option<Activity>, Self::Err> {
        // The upsert returns a row only when the line, kind or listening
        // session changed, and
        // only then notifies: an unchanged report writes and sends nothing.
        // The notification carries this span's context, so every replica's
        // relay joins the report's trace.
        let traceparent = telemetry::traceparent();
        let row = sqlx::query!(
            r#"
            WITH written AS (
                INSERT INTO team_agent_activity AS stored
                    (user_id, line, kind, listening_until, updated_at)
                VALUES ($1, $2, $3, $6, now())
                ON CONFLICT (user_id) DO UPDATE
                SET line = EXCLUDED.line,
                    kind = EXCLUDED.kind,
                    listening_until = EXCLUDED.listening_until,
                    updated_at = EXCLUDED.updated_at
                WHERE (stored.line, stored.kind, stored.listening_until)
                    IS DISTINCT FROM (EXCLUDED.line, EXCLUDED.kind, EXCLUDED.listening_until)
                RETURNING user_id, line, kind, listening_until, updated_at
            )
            SELECT written.line, written.kind AS "kind: ActivityKind", written.updated_at,
                   written.listening_until
            FROM written
            CROSS JOIN LATERAL pg_notify(
                $4,
                json_build_object(
                    'user_id', written.user_id,
                    'activity', json_build_object(
                        'line', written.line,
                        'kind', written.kind,
                        'at', written.updated_at,
                        'listeningUntil', written.listening_until
                    ),
                    'traceparent', $5::text
                )::text
            ) AS notified
            "#,
            agent.as_ref(),
            line.as_str(),
            kind.as_ref(),
            ACTIVITY_CHANGED_CHANNEL,
            traceparent,
            listening_until,
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| activity(row.line, row.kind, row.updated_at, row.listening_until))
            .transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn read(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Activity>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT line, kind AS "kind: ActivityKind", updated_at, listening_until
            FROM team_agent_activity
            WHERE user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| activity(row.line, row.kind, row.updated_at, row.listening_until))
            .transpose()
    }
}

/// Changed lines this process hears, its own included (Postgres delivers a
/// `NOTIFY` to the sending session's listeners too). A change sent while
/// the connection is down is lost, so every reconnect sends
/// [`ActivityEvent::Resync`] and the subscribers read their lines again.
#[derive(Clone)]
pub struct PgActivityChanges {
    events: broadcast::Sender<ActivityEvent>,
}

impl PgActivityChanges {
    /// Listen on `pool`'s database until `shutdown`, on a task `tracker`
    /// tracks. Returns once the first attempt to listen has finished, so a
    /// change made after it is heard; a failed attempt is retried in the
    /// background.
    pub async fn listen(pool: PgPool, tracker: &TaskTracker, shutdown: CancellationToken) -> Self {
        let (events, _) = broadcast::channel(256);
        let sender = events.clone();
        let first = subscribe(&pool).await;
        tracker.spawn(async move {
            let mut listener = first;
            loop {
                let failure = match listener {
                    Ok(listener) => tokio::select! {
                        biased;
                        () = shutdown.cancelled() => return,
                        failure = relay(listener, &sender) => failure,
                    },
                    Err(error) => Some(error),
                };
                if let Some(error) = &failure {
                    tracing::warn!(error = %error, "agent activity listener failed; reconnecting");
                    tokio::select! {
                        biased;
                        () = shutdown.cancelled() => return,
                        () = tokio::time::sleep(RECONNECT_DELAY) => {}
                    }
                } else {
                    tracing::warn!("agent activity listener lost its connection; reconnecting");
                }
                listener = subscribe(&pool).await;
                // Listening again before the resync, so a line written
                // after a subscriber's re-read is heard.
                if listener.is_ok() {
                    // Nobody subscribed is not an error: nothing shows a line.
                    let _ = sender.send(ActivityEvent::Resync);
                }
            }
        });
        Self { events }
    }
}

async fn subscribe(pool: &PgPool) -> Result<PgListener, sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen(ACTIVITY_CHANGED_CHANNEL).await?;
    Ok(listener)
}

/// Relay notifications until the connection is lost (`None`) or fails
/// (the error). `try_recv`, not `recv`: `recv` reconnects a lost
/// connection without saying so, and changes sent meanwhile would be lost
/// unnoticed.
async fn relay(
    mut listener: PgListener,
    events: &broadcast::Sender<ActivityEvent>,
) -> Option<sqlx::Error> {
    loop {
        let notification = match listener.try_recv().await {
            Ok(Some(notification)) => notification,
            Ok(None) => return None,
            Err(error) => return Some(error),
        };
        match serde_json::from_str::<ActivityChange>(notification.payload()) {
            Ok(change) => relay_change(change, events),
            // The error would quote the payload, which holds the line.
            Err(_) => tracing::warn!("unreadable agent activity notification"),
        }
    }
}

/// Pass one heard change on, in its own span under the report that wrote
/// it. The change then carries this span's context for whatever shows it.
fn relay_change(mut change: ActivityChange, events: &broadcast::Sender<ActivityEvent>) {
    let span = tracing::info_span!(
        "team_agent_activity.relay",
        agent.user.id = Empty,
        activity.subscribers = Empty,
    );
    // Parented before the span is entered or recorded on.
    telemetry::attach(&span, change.traceparent.as_deref());
    span.record(
        "agent.user.id",
        agent_credentials::telemetry_id(change.user_id.as_ref()),
    );
    span.in_scope(|| {
        change.traceparent = telemetry::traceparent();
        // Nobody subscribed is not an error: nothing shows a line.
        let subscribers = events.send(ActivityEvent::Changed(change)).unwrap_or(0);
        span.record("activity.subscribers", subscribers);
    });
}

impl ActivityChanges for PgActivityChanges {
    fn subscribe(&self) -> broadcast::Receiver<ActivityEvent> {
        self.events.subscribe()
    }
}
