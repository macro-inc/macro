//! `Housekeeping`: background work a scheduler drives.
//!
//! `refresh_due` keeps idle grants alive: it refreshes tokens that expire
//! within the horizon with the same single-flight refresh calls use, so a
//! sweep racing calls still refreshes once. `expire_sessions` finishes
//! pending sessions past their expiry as `Expired`.
//!
//! A row the sweep can't refresh (provider down, Macro's client refused, no
//! refresher, a token with no refresh token that still works) stays active
//! with its old expiry, so `expiring` keeps returning it first. Each instance
//! therefore backs such rows off, doubling the wait each time up to a cap,
//! and asks `expiring` for that many more rows, so they never crowd out rows
//! it can refresh. Refreshes in a round run a few at a time, so one hung
//! provider doesn't hold the others up.

use async_trait::async_trait;
use futures::StreamExt;
use std::sync::PoisonError;
use tracing::Instrument;

use super::ConnectorService;
use super::refresh::Why;
use crate::conventions::with_issuing_client;
use crate::model::{ConnectionId, Error, MacroUserId, Result, Status};
use crate::ports::inbound::Housekeeping;

/// Overdue sessions read per round of `expire_sessions`.
const SESSION_BATCH: usize = 100;
/// Refreshes one `refresh_due` round runs at a time.
const REFRESH_CONCURRENCY: usize = 8;
/// The first wait after a row fails to refresh; doubled each time after.
const BACKOFF_BASE_SECS: u64 = 60;
/// The longest wait between attempts on one row.
const BACKOFF_CAP_SECS: u64 = 1_800;

/// A row the sweep couldn't refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Backoff {
    /// Failed attempts in a row.
    failures: u32,
    /// Not tried again before this (Unix seconds).
    retry_at: u64,
}

/// What one sweep attempt on a row came to.
enum Swept {
    /// This sweep refreshed it.
    Refreshed,
    /// Nothing left to do: refreshed by someone else, no longer due, or
    /// needing reauth (it has left `expiring`).
    Settled,
    /// Couldn't refresh it; it stays due. Back it off.
    Stuck,
}

#[async_trait]
impl Housekeeping for ConnectorService {
    async fn refresh_due(&self, horizon_secs: u64, limit: usize) -> Result<usize> {
        let span = tracing::info_span!(
            "connector.refresh_due",
            horizon_secs,
            limit,
            due = tracing::field::Empty,
            backed_off = tracing::field::Empty,
            refreshed = tracing::field::Empty,
            stuck = tracing::field::Empty,
        );
        async {
            let now = self.ports.clock.now();
            let before = now.saturating_add(horizon_secs);
            let waiting = self.backed_off(now);
            let due: Vec<_> = self
                .ports
                .connections
                .expiring(before, limit.saturating_add(waiting))
                .await?
                .into_iter()
                .filter(|(_, id)| !self.in_backoff(id, now))
                .take(limit)
                .collect();
            let span = tracing::Span::current();
            span.record("due", due.len());
            span.record("backed_off", waiting);
            let attempts: Vec<_> = due
                .into_iter()
                .map(|(user, id)| self.sweep_one(user, id, before))
                .collect();
            let outcomes: Vec<Swept> = futures::stream::iter(attempts)
                .buffer_unordered(REFRESH_CONCURRENCY)
                .collect()
                .await;
            let refreshed = outcomes
                .iter()
                .filter(|s| matches!(s, Swept::Refreshed))
                .count();
            let stuck = outcomes
                .iter()
                .filter(|s| matches!(s, Swept::Stuck))
                .count();
            span.record("refreshed", refreshed);
            span.record("stuck", stuck);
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
    /// One sweep attempt on a row, noted in the backoff.
    async fn sweep_one(&self, user: MacroUserId, id: ConnectionId, before: u64) -> Swept {
        let swept = match self.refresh_one(&user, &id, before).await {
            Ok(swept) => swept,
            // Revoked, or deleted meanwhile: it has left `expiring`.
            Err(Error::NeedsReauth(_) | Error::NotFound) => Swept::Settled,
            Err(e) => {
                tracing::info!(connection = %id.0, error = super::error_kind(&e), "connector.refresh_due_failed");
                Swept::Stuck
            }
        };
        self.note(&id, &swept, self.ports.clock.now());
        swept
    }

    /// Refreshes one connection if it is still due before `before`.
    async fn refresh_one(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        before: u64,
    ) -> Result<Swept> {
        let row = self.ports.connections.get(user, id).await?;
        let still_due = row.expires_at.is_some_and(|t| t < before);
        if row.connection.status == Status::NeedsReauth || !still_due {
            return Ok(Swept::Settled);
        }
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = self.catalog.get(&row.connection.provider, &config).await?;
        if spec.refresher.is_none() {
            // Nothing can refresh it; keep it from crowding the sweep.
            return Ok(Swept::Stuck);
        }
        let credential = self.open(&row).await?;
        let fresh = self
            .refresh(&spec, &row, row.version, &credential, Why::Due)
            .await?;
        Ok(if fresh.refreshed {
            Swept::Refreshed
        } else {
            Swept::Settled
        })
    }

    /// Rows in backoff at `now`. Forgets entries long past their retry time:
    /// a row still due would have been tried again since, so the row is gone
    /// or no longer due.
    fn backed_off(&self, now: u64) -> usize {
        let mut backoff = self.backoff.lock().unwrap_or_else(PoisonError::into_inner);
        backoff.retain(|_, b| b.retry_at.saturating_add(BACKOFF_CAP_SECS) > now);
        backoff.values().filter(|b| b.retry_at > now).count()
    }

    fn in_backoff(&self, id: &ConnectionId, now: u64) -> bool {
        self.backoff
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .is_some_and(|b| b.retry_at > now)
    }

    /// Records one attempt: a stuck row waits twice as long as last time (up
    /// to the cap); any other outcome clears its backoff.
    fn note(&self, id: &ConnectionId, swept: &Swept, now: u64) {
        let mut backoff = self.backoff.lock().unwrap_or_else(PoisonError::into_inner);
        if !matches!(swept, Swept::Stuck) {
            backoff.remove(id);
            return;
        }
        let failures = backoff.get(id).map_or(0, |b| b.failures).saturating_add(1);
        backoff.insert(
            id.clone(),
            Backoff {
                failures,
                retry_at: now.saturating_add(backoff_secs(failures)),
            },
        );
    }
}

/// The wait after `failures` failed attempts in a row: the base, doubled
/// per failure after the first, at most the cap.
fn backoff_secs(failures: u32) -> u64 {
    let doublings = failures.saturating_sub(1).min(u64::BITS - 1);
    BACKOFF_BASE_SECS
        .saturating_mul(1u64 << doublings)
        .min(BACKOFF_CAP_SECS)
}

#[cfg(test)]
mod test;
