//! Agents' status lines in `team_agent_activity`, and their changes from
//! every replica over one `LISTEN` connection per process.

use std::str::FromStr as _;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::domain::activity::{
    Activity, ActivityChange, ActivityChanges, ActivityEvent, ActivityKind, ActivityLine,
    ActivityStore,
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

fn activity(line: String, kind: &str, at: DateTime<Utc>) -> Result<Activity, PgActivityError> {
    Ok(Activity {
        line: ActivityLine::try_new(&line).map_err(|_| PgActivityError::Malformed)?,
        kind: ActivityKind::from_str(kind).map_err(|_| PgActivityError::Malformed)?,
        at,
    })
}

impl ActivityStore for PgActivityStore {
    type Err = PgActivityError;

    #[tracing::instrument(skip_all, err)]
    async fn write(
        &self,
        agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: ActivityKind,
    ) -> Result<Option<Activity>, Self::Err> {
        // The upsert returns a row only when the line or kind changed, and
        // only then notifies: an unchanged report writes and sends nothing.
        let row = sqlx::query!(
            r#"
            WITH written AS (
                INSERT INTO team_agent_activity AS stored (user_id, line, kind, updated_at)
                VALUES ($1, $2, $3, now())
                ON CONFLICT (user_id) DO UPDATE
                SET line = EXCLUDED.line, kind = EXCLUDED.kind, updated_at = EXCLUDED.updated_at
                WHERE (stored.line, stored.kind) IS DISTINCT FROM (EXCLUDED.line, EXCLUDED.kind)
                RETURNING user_id, line, kind, updated_at
            )
            SELECT written.line, written.kind, written.updated_at
            FROM written
            CROSS JOIN LATERAL pg_notify(
                $4,
                json_build_object(
                    'user_id', written.user_id,
                    'activity', json_build_object(
                        'line', written.line,
                        'kind', written.kind,
                        'at', written.updated_at
                    )
                )::text
            ) AS notified
            "#,
            agent.as_ref(),
            line.as_str(),
            kind.as_ref(),
            ACTIVITY_CHANGED_CHANNEL,
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| activity(row.line, &row.kind, row.updated_at))
            .transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn read(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Activity>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT line, kind, updated_at
            FROM team_agent_activity
            WHERE user_id = $1
            "#,
            agent.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|row| activity(row.line, &row.kind, row.updated_at))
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
            Ok(change) => {
                let _ = events.send(ActivityEvent::Changed(change));
            }
            // The error would quote the payload, which holds the line.
            Err(_) => tracing::warn!("unreadable agent activity notification"),
        }
    }
}

impl ActivityChanges for PgActivityChanges {
    fn subscribe(&self) -> broadcast::Receiver<ActivityEvent> {
        self.events.subscribe()
    }
}
