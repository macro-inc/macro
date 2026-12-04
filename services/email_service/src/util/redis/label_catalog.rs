use crate::util::redis::RedisClient;
use anyhow::Context;
use std::time::Duration;
use uuid::Uuid;

impl RedisClient {
    /// Claims a mailbox's label catalog refresh window with
    /// `SET label_catalog_refresh:{link_id} 1 NX PX every`: true for the one
    /// caller that should read Gmail's catalog, false while the last refresh
    /// is more recent than `every`. The key simply expires, so a refresh that
    /// fails waits for the next window rather than retrying against a
    /// throttled mailbox.
    pub async fn claim_label_catalog_refresh(
        &self,
        link_id: Uuid,
        every: Duration,
    ) -> anyhow::Result<bool> {
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for the label catalog refresh")?;
        let claimed: Option<String> = redis::cmd("SET")
            .arg(format!("label_catalog_refresh:{link_id}"))
            .arg("1")
            .arg("NX")
            .arg("PX")
            .arg(u64::try_from(every.as_millis()).unwrap_or(u64::MAX))
            .query_async(&mut con)
            .await
            .context("Failed to claim the label catalog refresh")?;
        Ok(claimed.is_some())
    }
}
