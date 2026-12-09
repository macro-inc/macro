//! Hears commits to agents' logs over one `LISTEN` connection, so a long
//! poll answers as soon as an event commits.

use std::sync::Arc;

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::EVENT_COMMITTED_CHANNEL;
use teammate_events_core::ports::{EventSignals, EventSubscription};

/// How long a failed listener waits before connecting again.
const RECONNECT_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

/// Commits buffered for slow subscribers; one that falls further behind
/// reads its log again.
const BUFFERED_COMMITS: usize = 1024;

/// Sent to every subscriber when the listener reconnects: a commit may
/// have been missed while it was down.
const EVERY_AGENT: &str = "";

/// [`EventSignals`] over `LISTEN teammate_event_committed`.
#[derive(Clone)]
pub struct PgEventSignals {
    commits: broadcast::Sender<Arc<str>>,
}

impl PgEventSignals {
    /// Listen on `pool`'s database until `shutdown`, on a task `tracker`
    /// tracks. Returns once the first attempt to listen has finished; a
    /// failed attempt is retried in the background.
    pub async fn listen(pool: PgPool, tracker: &TaskTracker, shutdown: CancellationToken) -> Self {
        let (commits, _) = broadcast::channel(BUFFERED_COMMITS);
        let first = subscribe(&pool).await;
        let relayed = commits.clone();
        tracker.spawn(async move {
            let mut listener = first;
            loop {
                let error = match listener {
                    Ok(listener) => tokio::select! {
                        biased;
                        () = shutdown.cancelled() => return,
                        error = relay(listener, &relayed) => error,
                    },
                    Err(error) => error,
                };
                tracing::warn!(error = %error, "teammate event listener failed; reconnecting");
                tokio::select! {
                    biased;
                    () = shutdown.cancelled() => return,
                    () = tokio::time::sleep(RECONNECT_DELAY) => {}
                }
                listener = subscribe(&pool).await;
                if listener.is_ok() {
                    // Ignored when nobody waits.
                    let _ = relayed.send(Arc::from(EVERY_AGENT));
                }
            }
        });
        Self { commits }
    }
}

async fn subscribe(pool: &PgPool) -> Result<PgListener, sqlx::Error> {
    let mut listener = PgListener::connect_with(pool).await?;
    listener.listen(EVENT_COMMITTED_CHANNEL).await?;
    Ok(listener)
}

/// Relay commits until the connection fails for good.
async fn relay(mut listener: PgListener, commits: &broadcast::Sender<Arc<str>>) -> sqlx::Error {
    loop {
        match listener.recv().await {
            // Ignored when nobody waits.
            Ok(notification) => {
                let _ = commits.send(Arc::from(notification.payload()));
            }
            Err(error) => return error,
        }
    }
}

impl EventSignals for PgEventSignals {
    type Subscription = PgEventSubscription;

    fn subscribe(&self, agent: &MacroUserIdStr<'_>) -> PgEventSubscription {
        PgEventSubscription {
            commits: self.commits.subscribe(),
            agent: agent.as_ref().to_owned(),
        }
    }
}

/// One agent's commits.
pub struct PgEventSubscription {
    commits: broadcast::Receiver<Arc<str>>,
    agent: String,
}

impl EventSubscription for PgEventSubscription {
    async fn changed(&mut self) {
        loop {
            match self.commits.recv().await {
                Ok(agent) if *agent == *self.agent || *agent == *EVERY_AGENT => return,
                Ok(_) => {}
                // Fell behind: one of the missed commits may be this agent's.
                Err(broadcast::error::RecvError::Lagged(_)) => return,
                // The listener stopped with the service; the read's own
                // deadline ends the wait.
                Err(broadcast::error::RecvError::Closed) => std::future::pending().await,
            }
        }
    }
}
