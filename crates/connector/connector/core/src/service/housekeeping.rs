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
//!
//! Each round's `connector.refresh_due` span carries
//! `oldest_due_age_seconds`, housekeeping's lag: how long the oldest due
//! token has been due (0 when none is). Monitors read it; renaming it
//! silences them.

use async_trait::async_trait;
use futures::StreamExt;
use std::sync::PoisonError;
use tracing::Instrument;

use super::ConnectorService;
use super::refresh::Why;
use crate::conventions::with_issuing_client;
use crate::model::{ConnectionId, Error, MacroUserId, Result, Status, StoredConnection};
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
    /// The row's token expiry when last read, for the lag gauge.
    expires_at: Option<u64>,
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
            oldest_due_age_seconds = tracing::field::Empty,
        );
        let round = span.clone();
        async {
            let now = self.ports.clock.now();
            let before = now.saturating_add(horizon_secs);
            let waiting = self.backed_off(now);
            let expiring = self
                .ports
                .connections
                .expiring(before, limit.saturating_add(waiting))
                .await?;
            // `expiring` lists oldest first, backed-off rows included, so its
            // first row is the oldest due one. Its expiry comes from the
            // backoff (a row waiting) or from the sweep's own read of it (any
            // other row is the first one swept): no extra read.
            let oldest = expiring.first().map(|(_, id)| id.clone());
            let oldest_waiting = oldest.as_ref().and_then(|id| self.waiting_expiry(id, now));
            let due: Vec<_> = expiring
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
            let outcomes: Vec<(ConnectionId, Swept, Option<u64>)> = futures::stream::iter(attempts)
                .buffer_unordered(REFRESH_CONCURRENCY)
                .collect()
                .await;
            let refreshed = outcomes
                .iter()
                .filter(|(_, s, _)| matches!(s, Swept::Refreshed))
                .count();
            let stuck = outcomes
                .iter()
                .filter(|(_, s, _)| matches!(s, Swept::Stuck))
                .count();
            span.record("refreshed", refreshed);
            span.record("stuck", stuck);
            let oldest_expiry = match &oldest {
                None => None,
                Some(_) if oldest_waiting.is_some() => oldest_waiting,
                Some(oldest) => outcomes
                    .iter()
                    .find(|(id, _, _)| id == oldest)
                    .and_then(|(_, _, expires_at)| *expires_at),
            };
            // Recorded on the round's span itself, which is current here.
            match (&oldest, oldest_expiry) {
                (None, _) => {
                    round.record("oldest_due_age_seconds", 0);
                }
                (Some(_), Some(expires_at)) => {
                    round.record(
                        "oldest_due_age_seconds",
                        due_age(expires_at, now, horizon_secs),
                    );
                }
                // The row couldn't be read: no gauge this round.
                (Some(_), None) => {}
            }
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
    /// One sweep attempt on a row, noted in the backoff. Returns the row's
    /// expiry as read (`None` when it couldn't be read).
    async fn sweep_one(
        &self,
        user: MacroUserId,
        id: ConnectionId,
        before: u64,
    ) -> (ConnectionId, Swept, Option<u64>) {
        let (result, expires_at) = match self.ports.connections.get(&user, &id).await {
            Ok(row) => (self.refresh_row(&row, before).await, row.expires_at),
            Err(e) => (Err(e), None),
        };
        let swept = match result {
            Ok(swept) => swept,
            // Revoked, or deleted meanwhile: it has left `expiring`.
            Err(Error::NeedsReauth(_) | Error::NotFound) => Swept::Settled,
            Err(e) => {
                tracing::info!(connection = %id.0, error = super::error_kind(&e), "connector.refresh_due_failed");
                Swept::Stuck
            }
        };
        self.note(&id, &swept, expires_at, self.ports.clock.now());
        (id, swept, expires_at)
    }

    /// Refreshes the row just read if it is still due before `before`.
    async fn refresh_row(&self, row: &StoredConnection, before: u64) -> Result<Swept> {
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
        let credential = self.open(row).await?;
        let fresh = self
            .refresh(&spec, row, row.version, &credential, Why::Due)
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

    /// The expiry last read for `id` when it is waiting out a backoff at
    /// `now`; `None` otherwise or when it was never read.
    fn waiting_expiry(&self, id: &ConnectionId, now: u64) -> Option<u64> {
        self.backoff
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .filter(|b| b.retry_at > now)
            .and_then(|b| b.expires_at)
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
    fn note(&self, id: &ConnectionId, swept: &Swept, expires_at: Option<u64>, now: u64) {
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
                expires_at,
            },
        );
    }
}

/// How long a token expiring at `expires_at` has been due at `now`: due
/// means it expires within the horizon, so it has been due since
/// `expires_at - horizon`. Housekeeping's lag: a healthy sweep keeps the
/// oldest under a round's interval.
fn due_age(expires_at: u64, now: u64, horizon_secs: u64) -> u64 {
    now.saturating_sub(expires_at.saturating_sub(horizon_secs))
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
