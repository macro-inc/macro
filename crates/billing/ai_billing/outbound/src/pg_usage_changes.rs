//! Usage changes over Postgres NOTIFY: the publisher the billing service
//! announces through, and the listener each live-usage process runs. The
//! channel and payload belong to `ai_usage`, whose usage writer announces
//! counted rows on the same channel.

#[cfg(test)]
mod test;

use ai_billing_core::realtime::{
    ReceivedUsageChange, UsageChange, UsageChangePublisher, UsageChangeSource,
};
use ai_usage_outbound::usage_changes::{self, USAGE_CHANGED_CHANNEL, UsageChangeNotice};
use rootcause::Report;
use rootcause::prelude::ResultExt as _;
use sqlx::PgPool;
use sqlx::postgres::PgListener;

/// Announces billing changes with `pg_notify`, after their writes committed.
#[derive(Clone)]
pub struct PgUsageChangePublisher {
    pool: PgPool,
}

impl PgUsageChangePublisher {
    /// Announce on the database the billing tables live in.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl UsageChangePublisher for PgUsageChangePublisher {
    async fn publish(&self, change: UsageChange) {
        let notice = UsageChangeNotice::current(change);
        if let Err(error) = usage_changes::notify(&self.pool, &notice).await {
            tracing::warn!(error = ?error, "failed to announce an ai billing change");
        }
    }
}

/// Listens on its own connection for every announced change.
pub struct PgUsageChangeListener {
    listener: PgListener,
}

impl PgUsageChangeListener {
    /// Open a listening connection with `pool`'s options (not one of its
    /// connections) and start listening.
    #[tracing::instrument(skip_all, err)]
    pub async fn connect(pool: &PgPool) -> Result<Self, Report> {
        let mut listener = PgListener::connect_with(pool)
            .await
            .context("failed to open the ai usage change listener")?;
        listener
            .listen(USAGE_CHANGED_CHANNEL)
            .await
            .context("failed to listen for ai usage changes")?;
        Ok(Self { listener })
    }
}

impl UsageChangeSource for PgUsageChangeListener {
    async fn recv(&mut self) -> Result<ReceivedUsageChange, Report> {
        loop {
            // `None`: the connection dropped, and the next call reconnects.
            // What was announced meanwhile is lost.
            let Some(notification) = self
                .listener
                .try_recv()
                .await
                .context("failed to receive an ai usage change")?
            else {
                return Ok(ReceivedUsageChange::Missed);
            };
            match serde_json::from_str::<UsageChangeNotice>(notification.payload()) {
                Ok(notice) => {
                    let span = tracing::info_span!(
                        parent: None,
                        "ai_billing.usage_changed",
                        ai_billing.change_scope = notice.change.scope(),
                        ai_billing.woken = tracing::field::Empty,
                    );
                    usage_changes::adopt(&span, notice.traceparent.as_deref());
                    return Ok(ReceivedUsageChange::Changed {
                        change: notice.change,
                        span,
                    });
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "ignoring a malformed ai usage change");
                }
            }
        }
    }
}
