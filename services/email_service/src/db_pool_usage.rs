//! Logs the API's database pool occupancy once a minute, so a pool that loses
//! connections shows in the logs well before requests time out waiting for one.
//! The fields carry the names of document-storage-service's pool metrics
//! (`db.client.connection.*`).

use sqlx::PgPool;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const REPORT_INTERVAL: Duration = Duration::from_secs(60);

pub(crate) async fn report(pool: PgPool, cancel: CancellationToken) {
    let mut ticker = tokio::time::interval(REPORT_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            () = cancel.cancelled() => break,
            _ = ticker.tick() => {}
        }
        let size = pool.size();
        let idle = u32::try_from(pool.num_idle()).unwrap_or(u32::MAX);
        tracing::info!(
            db.client.connection.used = size.saturating_sub(idle),
            db.client.connection.idle = idle,
            db.client.connection.max = pool.options().get_max_connections(),
            "database pool usage"
        );
    }
}
