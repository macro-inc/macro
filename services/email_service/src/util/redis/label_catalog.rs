use crate::util::redis::RedisClient;
use anyhow::Context;
use std::time::Duration;
use uuid::Uuid;

#[cfg(test)]
mod test;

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

    /// Reserves a look's request for a fresh read of the mailbox's Gmail
    /// catalog: false while `label_catalog_refresh:{link_id}` says the catalog
    /// was read within its window, otherwise
    /// `SET label_catalog_look:{link_id} 1 NX PX every`, so one look per
    /// window queues a read however many tabs and delegates are looking.
    pub async fn reserve_label_catalog_look(
        &self,
        link_id: Uuid,
        every: Duration,
    ) -> anyhow::Result<bool> {
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for the label catalog look")?;
        let read_recently: bool = redis::cmd("EXISTS")
            .arg(format!("label_catalog_refresh:{link_id}"))
            .query_async(&mut con)
            .await
            .context("Failed to read the label catalog refresh window")?;
        if read_recently {
            return Ok(false);
        }
        let reserved: Option<String> = redis::cmd("SET")
            .arg(format!("label_catalog_look:{link_id}"))
            .arg("1")
            .arg("NX")
            .arg("PX")
            .arg(u64::try_from(every.as_millis()).unwrap_or(u64::MAX))
            .query_async(&mut con)
            .await
            .context("Failed to reserve the label catalog look")?;
        Ok(reserved.is_some())
    }

    /// Gives back a look's reservation whose read could not be queued.
    pub async fn release_label_catalog_look(&self, link_id: Uuid) -> anyhow::Result<()> {
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for the label catalog look")?;
        let _: () = redis::cmd("DEL")
            .arg(format!("label_catalog_look:{link_id}"))
            .query_async(&mut con)
            .await
            .context("Failed to release the label catalog look")?;
        Ok(())
    }

    /// The label ids a fresh read of the mailbox's Gmail catalog lacked
    /// within the last window (`label_catalog_unlisted:{link_id}`).
    pub async fn unlisted_labels(&self, link_id: Uuid) -> anyhow::Result<Vec<String>> {
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for unlisted labels")?;
        redis::cmd("SMEMBERS")
            .arg(format!("label_catalog_unlisted:{link_id}"))
            .query_async(&mut con)
            .await
            .context("Failed to read unlisted labels")
    }

    /// Remembers label ids a fresh read of the mailbox's Gmail catalog
    /// lacked, for `every` from now.
    pub async fn remember_unlisted_labels(
        &self,
        link_id: Uuid,
        labels: &[String],
        every: Duration,
    ) -> anyhow::Result<()> {
        if labels.is_empty() {
            return Ok(());
        }
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for unlisted labels")?;
        let key = format!("label_catalog_unlisted:{link_id}");
        let _: () = redis::pipe()
            .atomic()
            .cmd("SADD")
            .arg(&key)
            .arg(labels)
            .ignore()
            .cmd("PEXPIRE")
            .arg(&key)
            .arg(u64::try_from(every.as_millis()).unwrap_or(u64::MAX))
            .ignore()
            .query_async(&mut con)
            .await
            .context("Failed to remember unlisted labels")?;
        Ok(())
    }

    /// Claims an import's one report of label ids Gmail's label list doesn't
    /// name, with `SET bf_unlisted_labels_reported:{job} 1 NX EX`: true for the
    /// first caller per job.
    pub async fn claim_unlisted_labels_report(&self, job: Uuid) -> anyhow::Result<bool> {
        let mut con = self
            .inner
            .get_multiplexed_async_connection()
            .await
            .context("Failed to get a Redis connection for the unlisted labels report")?;
        let claimed: Option<String> = redis::cmd("SET")
            .arg(format!("bf_unlisted_labels_reported:{job}"))
            .arg("1")
            .arg("NX")
            .arg("EX")
            .arg(7 * 24 * 60 * 60)
            .query_async(&mut con)
            .await
            .context("Failed to claim the unlisted labels report")?;
        Ok(claimed.is_some())
    }
}
