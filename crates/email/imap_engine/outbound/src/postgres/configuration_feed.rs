//! LISTEN on `imap_config_changed`, the trigger-fed channel of changed links.
use imap_engine_core::ports::ConfigurationFeed;
use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

const CHANNEL: &str = "imap_config_changed";
const RECONNECT_DELAY: Duration = Duration::from_secs(1);

/// Holds one pooled connection while following.
pub struct PgConfigurationFeed {
    pool: PgPool,
}
impl PgConfigurationFeed {
    /// Listen through the engine's pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl ConfigurationFeed for PgConfigurationFeed {
    async fn follow(&self, wake: &(dyn Fn(Uuid) + Send + Sync), stopped: CancellationToken) {
        let mut listener = loop {
            let connect = async {
                let mut listener = sqlx::postgres::PgListener::connect_with(&self.pool).await?;
                listener.listen(CHANNEL).await?;
                Ok::<_, sqlx::Error>(listener)
            };
            let result = tokio::select! {
                biased;
                _ = stopped.cancelled() => return,
                result = connect => result,
            };
            match result {
                Ok(listener) => break listener,
                Err(error) => {
                    tracing::warn!(?error, "IMAP configuration listener unavailable");
                    tokio::select! {
                        biased;
                        _ = stopped.cancelled() => return,
                        _ = tokio::time::sleep(RECONNECT_DELAY) => {},
                    }
                }
            }
        };
        loop {
            let notification = tokio::select! {
                biased;
                _ = stopped.cancelled() => return,
                result = listener.recv() => result,
            };
            match notification {
                Ok(notification) => {
                    if let Ok(link) = notification.payload().parse::<Uuid>() {
                        wake(link);
                    }
                }
                Err(error) => {
                    tracing::warn!(?error, "IMAP configuration notification connection lost");
                    // PgListener reconnects on the next receive; pace failed
                    // reconnects while the database is unavailable.
                    tokio::select! {
                        biased;
                        _ = stopped.cancelled() => return,
                        _ = tokio::time::sleep(RECONNECT_DELAY) => {},
                    }
                }
            }
        }
    }
}
