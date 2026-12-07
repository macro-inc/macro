//! `Housekeeping`: background work a scheduler drives.
//!
//! `refresh_due` keeps idle grants alive: it refreshes tokens that are due
//! (`refresh::due_at`: within the horizon of expiring, or past half their
//! lifetime when that is sooner) with the same single-flight refresh calls
//! use, so a sweep racing calls still refreshes once. `expiring` lists rows
//! within the horizon; one there that isn't due yet (a short-lived token
//! refreshed less than half its life ago) waits, like a backed-off row,
//! until it is. `expire_sessions` finishes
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
//! token among the rows the round read or remembers has been due (0 when
//! none is). Monitors read it; renaming it
//! silences them.

use async_trait::async_trait;
use futures::StreamExt;
use std::sync::PoisonError;
use tracing::Instrument;

use super::ConnectorService;
use super::refresh::{Why, due_at};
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

/// A row the sweep couldn't refresh, or that isn't due yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Backoff {
    /// Failed attempts in a row (0 for a row waiting until it is due).
    failures: u32,
    /// Not tried again before this (Unix seconds).
    retry_at: u64,
    /// When the row's token was due when last read, for the lag gauge.
    due_at: Option<u64>,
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
    /// Within the horizon but not due until then (half its lifetime left).
    NotYet(u64),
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
            // When each listed row fell due, from the backoff (a row waiting)
            // or from the sweep's own read of it: no extra read.
            let remembered: Vec<Option<u64>> = expiring
                .iter()
                .map(|(_, id)| self.waiting_due(id, now))
                .collect();
            let listed = !expiring.is_empty();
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
                .map(|(user, id)| self.sweep_one(user, id, now, horizon_secs))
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
            let oldest_due = remembered
                .into_iter()
                .flatten()
                .chain(outcomes.iter().filter_map(|(_, _, due)| *due))
                .min();
            // Recorded on the round's span itself, which is current here.
            match (listed, oldest_due) {
                (false, _) => {
                    round.record("oldest_due_age_seconds", 0);
                }
                (true, Some(due)) => {
                    round.record("oldest_due_age_seconds", now.saturating_sub(due));
                }
                // No listed row could be read: no gauge this round.
                (true, None) => {}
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
    /// One sweep attempt on a row, noted in the backoff. Returns when the
    /// row's token fell due as read (`None` when it couldn't be read or has
    /// no expiry).
    async fn sweep_one(
        &self,
        user: MacroUserId,
        id: ConnectionId,
        now: u64,
        horizon_secs: u64,
    ) -> (ConnectionId, Swept, Option<u64>) {
        let (result, due) = match self.ports.connections.get(&user, &id).await {
            Ok(row) => {
                let due = row
                    .expires_at
                    .map(|t| due_at(t, row.issued_at, horizon_secs));
                (self.refresh_row(&row, due, now).await, due)
            }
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
        self.note(&id, &swept, due, self.ports.clock.now());
        // A row waiting until it is due isn't due: no lag.
        let due = if matches!(swept, Swept::NotYet(_)) {
            None
        } else {
            due
        };
        (id, swept, due)
    }

    /// Refreshes the row just read, whose token is due at `due`, if it is
    /// due by `now`.
    async fn refresh_row(
        &self,
        row: &StoredConnection,
        due: Option<u64>,
        now: u64,
    ) -> Result<Swept> {
        let Some(due) = due else {
            return Ok(Swept::Settled);
        };
        if row.connection.status == Status::NeedsReauth {
            return Ok(Swept::Settled);
        }
        // Due strictly before now: a token expiring exactly at the horizon
        // waits a round.
        if due >= now {
            return Ok(Swept::NotYet(due));
        }
        let config = with_issuing_client(&row.config, row.client.as_ref());
        let spec = self.catalog.get(&row.connection.provider, &config).await?;
        if spec.refresher.is_none() {
            // Nothing can refresh it; keep it from crowding the sweep.
            return Ok(Swept::Stuck);
        }
        let credential = self.open_for_use(row).await?;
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

    /// When `id`'s token fell due as last read, when it is waiting out a
    /// backoff at `now` after failing to refresh; `None` otherwise (a row
    /// waiting until it is due isn't due).
    fn waiting_due(&self, id: &ConnectionId, now: u64) -> Option<u64> {
        self.backoff
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .filter(|b| b.retry_at > now && b.failures > 0)
            .and_then(|b| b.due_at)
    }

    fn in_backoff(&self, id: &ConnectionId, now: u64) -> bool {
        self.backoff
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .is_some_and(|b| b.retry_at > now)
    }

    /// Records one attempt: a stuck row waits twice as long as last time (up
    /// to the cap), a row not due yet waits until it is; any other outcome
    /// clears its backoff.
    fn note(&self, id: &ConnectionId, swept: &Swept, due_at: Option<u64>, now: u64) {
        let mut backoff = self.backoff.lock().unwrap_or_else(PoisonError::into_inner);
        match swept {
            Swept::Stuck => {}
            Swept::NotYet(at) => {
                backoff.insert(
                    id.clone(),
                    Backoff {
                        failures: 0,
                        retry_at: *at,
                        due_at,
                    },
                );
                return;
            }
            Swept::Refreshed | Swept::Settled => {
                backoff.remove(id);
                return;
            }
        }
        let failures = backoff.get(id).map_or(0, |b| b.failures).saturating_add(1);
        backoff.insert(
            id.clone(),
            Backoff {
                failures,
                retry_at: now.saturating_add(backoff_secs(failures)),
                due_at,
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
