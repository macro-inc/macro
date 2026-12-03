//! Relay committed send-attempt invalidations to the attempt owner's sockets.

use std::time::Duration;

use connection_gateway_client::client::ConnectionGatewayClient;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use sqlx::{
    Acquire as _,
    postgres::{PgAdvisoryLock, PgListener},
};
use tokio_util::sync::CancellationToken;

const CHANNEL: &str = "pending_email_sends_changed";

/// Run the best-effort relay while this worker is running.
pub async fn run(db_url: &str, gateway: ConnectionGatewayClient, stop: CancellationToken) {
    loop {
        tokio::select! {
            _ = stop.cancelled() => return,
            result = relay(db_url, &gateway) => {
                if let Err(error) = result {
                    tracing::warn!(?error, "pending email sends listener disconnected");
                }
            }
        }

        tokio::select! {
            _ = stop.cancelled() => return,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
    }
}

async fn relay(db_url: &str, gateway: &ConnectionGatewayClient) -> Result<(), sqlx::Error> {
    // The lock and LISTEN belong to the same dedicated session. Replicas wait
    // for that session to close, then one of them takes over the relay.
    let mut listener = PgListener::connect(db_url).await?;
    listener.eager_reconnect(false);
    let lock = PgAdvisoryLock::new(CHANNEL);
    lock.acquire((&mut listener).acquire().await?).await?.leak();
    listener.listen(CHANNEL).await?;

    tracing::info!("listening for pending email send changes");
    while let Some(notification) = listener.try_recv().await? {
        let Ok(owner) = MacroUserIdStr::parse_from_str(notification.payload()) else {
            tracing::warn!("ignored invalid pending email sends notification");
            continue;
        };

        if send_change(gateway, owner).await.is_err() {
            tracing::warn!("failed to deliver pending email sends change");
        }
    }
    Ok(())
}

#[tracing::instrument(skip_all)]
async fn send_change(
    gateway: &ConnectionGatewayClient,
    owner: MacroUserIdStr<'_>,
) -> anyhow::Result<()> {
    gateway
        .batch_send_message(
            CHANNEL.into(),
            serde_json::json!({}),
            vec![EntityType::User.with_entity_str(owner.as_ref())],
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod test;
