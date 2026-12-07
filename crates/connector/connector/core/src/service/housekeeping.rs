//! `Housekeeping`: background work a scheduler drives.
//!
//! `refresh_due` keeps idle grants alive: it refreshes tokens that expire
//! within the horizon with the same single-flight refresh calls use, so a
//! sweep racing calls still refreshes once. `expire_sessions` finishes
//! pending sessions past their expiry as `Expired`.

use async_trait::async_trait;
use tracing::Instrument;

use super::ConnectorService;
use crate::conventions::with_issuing_client;
use crate::model::{ConnectionId, MacroUserId, Result, Status};
use crate::ports::inbound::Housekeeping;

/// Overdue sessions read per round of `expire_sessions`.
const SESSION_BATCH: usize = 100;

#[async_trait]
impl Housekeeping for ConnectorService {
    async fn refresh_due(&self, horizon_secs: u64, limit: usize) -> Result<usize> {
        let span = tracing::info_span!(
            "connector.refresh_due",
            horizon_secs,
            limit,
            due = tracing::field::Empty,
            refreshed = tracing::field::Empty,
        );
        async {
            let before = self.ports.clock.now().saturating_add(horizon_secs);
            let due = self.ports.connections.expiring(before, limit).await?;
            tracing::Span::current().record("due", due.len());
            let mut refreshed = 0;
            for (user, id) in due {
                match self.refresh_one(&user, &id, before).await {
                    Ok(true) => refreshed += 1,
                    Ok(false) => {}
                    Err(e) => {
                        tracing::info!(connection = %id.0, error = super::error_kind(&e), "connector.refresh_due_failed");
                    }
                }
            }
            tracing::Span::current().record("refreshed", refreshed);
            Ok(refreshed)
        }
        .instrument(span)
        .await
    }

    async fn expire_sessions(&self) -> Result<usize> {
        let span =
            tracing::info_span!("connector.expire_sessions", expired = tracing::field::Empty);
        async {
            let now = self.ports.clock.now();
            let mut expired = 0;
            loop {
                let overdue = self.ports.sessions.overdue(now, SESSION_BATCH).await?;
                let mut round = 0;
                for id in &overdue {
                    if self.expire(id).await {
                        round += 1;
                    }
                }
                expired += round;
                if overdue.len() < SESSION_BATCH || round == 0 {
                    break;
                }
            }
            tracing::Span::current().record("expired", expired);
            Ok(expired)
        }
        .instrument(span)
        .await
    }
}

impl ConnectorService {
    /// Refreshes one connection if it is still due before `before`; whether
    /// this sweep ran the refresher.
    async fn refresh_one(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        before: u64,
    ) -> Result<bool> {
        let row = self.ports.connections.get(user, id).await?;
        let still_due = row.expires_at.is_some_and(|t| t < before);
        if row.connection.status == Status::NeedsReauth || !still_due {
            return Ok(false);
        }
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = self.catalog.get(&row.connection.provider, &config).await?;
        if spec.refresher.is_none() {
            return Ok(false);
        }
        let credential = self.open(&row).await?;
        Ok(self
            .refresh(&spec, &row, row.version, &credential)
            .await?
            .refreshed)
    }
}

#[cfg(test)]
mod test;
