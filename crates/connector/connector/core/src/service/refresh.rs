//! The single-flight refresh the call pipeline and the housekeeping sweep
//! share, and what a revoked grant does to its connection.
//!
//! One refresh per connection at a time: the refresher runs behind
//! `RefreshLock`, after re-reading the row. If the row's version moved while
//! this request waited, someone else refreshed, and their credential is used
//! instead: with rotating refresh tokens a second refresh would spend a token
//! that is already spent and look like a revocation. The new credential is
//! saved with a compare-and-swap on the version read.
//!
//! A token with an expiry and no refresh token can't be refreshed, but it
//! works until it expires. A refresh started because it is about to expire
//! (`Why::Due`) that the refresher refuses therefore changes nothing while
//! the token still works: it is used until it expires or the provider
//! refuses it (a 401, `Why::Refused`), and only then is the connection
//! marked. A refused refresh token (`invalid_grant`) is marked at once.

use std::sync::atomic::{AtomicBool, Ordering};

use tracing::Instrument;

use super::ConnectorService;
use crate::conventions::with_issuing_client;
use crate::model::{
    ConnectionId, Credential, Error, Event, MacroUserId, Result, Status, StoredConnection,
};
use crate::provider::{ProviderSpec, Refreshed};

/// Why a refresh runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    /// The token expires soon (a call refreshing early, or the sweep).
    Due,
    /// The provider refused the token (a 401).
    Refused,
}

/// When a token expiring at `expires_at` is due for a refresh `lead_secs`
/// early: `lead_secs` before it expires, or half its lifetime before when
/// that is shorter (a six-minute token is due three minutes in, not every
/// time anyone looks). The lifetime runs from `issued_at`; without it,
/// `lead_secs` alone decides.
pub(super) fn due_at(expires_at: u64, issued_at: Option<u64>, lead_secs: u64) -> u64 {
    let lead = match issued_at {
        Some(issued) => lead_secs.min(expires_at.saturating_sub(issued) / 2),
        None => lead_secs,
    };
    expires_at.saturating_sub(lead)
}

/// Whether a credential expiring at `expires_at` still works at `now`.
pub(super) fn still_valid(expires_at: Option<u64>, now: u64) -> bool {
    expires_at.is_some_and(|t| t > now)
}

/// A credential fresh enough to use, and the row version it belongs to.
pub(super) struct Fresh {
    pub credential: Credential,
    pub version: u64,
    /// Whether this request ran the refresher (false: someone else had).
    pub refreshed: bool,
}

impl ConnectorService {
    /// Refreshes `read`'s credential once across every request racing on it.
    /// `old` is the credential this request holds and `version` the row
    /// version it came from.
    /// `NeedsReauth` (connection marked, Macro told) when the provider says
    /// the grant is gone or the spec can't refresh, unless `why` is `Due`
    /// and `old` is a token with no refresh token that hasn't expired yet:
    /// that is `Unavailable` ("can't refresh yet") and changes nothing. Any
    /// other error changes nothing.
    pub(super) async fn refresh(
        &self,
        spec: &ProviderSpec,
        read: &StoredConnection,
        version: u64,
        old: &Credential,
        why: Why,
    ) -> Result<Fresh> {
        let user = &read.connection.user;
        let id = &read.connection.id;
        let span = tracing::info_span!(
            "connector.refresh",
            connection = %id.0,
            provider = %read.connection.provider.0,
            outcome = tracing::field::Empty,
        );
        // The grant can't be renewed. Mark it, unless it is a token with no
        // refresh token that still works and nothing has refused yet.
        let deferred = AtomicBool::new(false);
        let cannot_refresh = || async {
            let unrenewable = matches!(old, Credential::Token { refresh: None, .. });
            if why == Why::Due
                && unrenewable
                && still_valid(old.expires_at(), self.ports.clock.now())
            {
                deferred.store(true, Ordering::Relaxed);
                return Error::Unavailable;
            }
            self.needs_reauth(user, id, version).await
        };
        let res = async {
            let Some(refresher) = &spec.refresher else {
                return Err(cannot_refresh().await);
            };
            let _guard = self.ports.refresh_lock.acquire(id).await?;
            let latest = self.ports.connections.get(user, id).await?;
            if latest.connection.status == Status::NeedsReauth {
                // A racing refresh found the grant revoked.
                return Err(Error::NeedsReauth(id.clone()));
            }
            if latest.version != version {
                let credential = self.open_for_use(&latest).await?;
                return Ok(Fresh {
                    credential,
                    version: latest.version,
                    refreshed: false,
                });
            }
            let config = with_issuing_client(&latest.config, latest.client.as_ref());
            match refresher.refresh(old, &config, &*self.ports.http).await {
                Ok(Refreshed::Fresh(new)) => {
                    let sealed = self.ports.vault.seal(user, id, &new).await?;
                    let swapped = self
                        .ports
                        .connections
                        .swap_sealed(
                            user,
                            id,
                            version,
                            sealed,
                            new.expires_at(),
                            Some(self.ports.clock.now()),
                        )
                        .await?;
                    if !swapped {
                        // Lost a race despite the lock; the caller may retry.
                        return Err(Error::Unavailable);
                    }
                    Ok(Fresh {
                        credential: new,
                        version: version + 1,
                        refreshed: true,
                    })
                }
                Ok(Refreshed::Revoked) | Err(Error::NeedsReauth(_)) => Err(cannot_refresh().await),
                Err(e) => Err(e),
            }
        }
        .instrument(span.clone())
        .await;
        let outcome = match &res {
            Ok(Fresh {
                refreshed: true, ..
            }) => "refreshed",
            Ok(_) => "reused",
            Err(Error::NeedsReauth(_)) => "revoked",
            Err(_) if deferred.load(Ordering::Relaxed) => "deferred",
            Err(_) => "failed",
        };
        span.record("outcome", outcome);
        res
    }

    /// [`Self::open`] for a credential about to be used (a call, a
    /// refresh): one that will never open marks the connection
    /// `NeedsReauth` and tells Macro ([`Self::needs_reauth`], so not if the
    /// row has moved on meanwhile), or Macro would go on showing a
    /// connection no call can use. `Unavailable` changes nothing.
    pub(super) async fn open_for_use(&self, row: &StoredConnection) -> Result<Credential> {
        match self.open(row).await {
            Err(Error::NeedsReauth(_)) => {
                let (user, id) = (&row.connection.user, &row.connection.id);
                Err(self.needs_reauth(user, id, row.version).await)
            }
            other => other,
        }
    }

    /// Opens a row's credential. A vault that can't answer now
    /// (`Unavailable`: KMS throttled or down) is `Unavailable`, safe to
    /// retry. A credential that doesn't open for any other reason can't be
    /// used: the user has to connect again (`NeedsReauth`). The row is left
    /// as it is; [`Self::open_for_use`] marks it.
    pub(super) async fn open(&self, row: &StoredConnection) -> Result<Credential> {
        let (user, id) = (&row.connection.user, &row.connection.id);
        self.ports
            .vault
            .open(user, id, &row.sealed)
            .await
            .map_err(|e| {
                tracing::warn!(connection = %id.0, error = super::error_kind(&e), "connector.vault_open_failed");
                match e {
                    Error::Unavailable => Error::Unavailable,
                    _ => Error::NeedsReauth(id.clone()),
                }
            })
    }

    /// Marks the connection `NeedsReauth`, tells Macro, and returns the error
    /// the caller gets. `version` is the row version of the credential the
    /// provider refused: if the row has moved past it (a reconnect or
    /// another refresh stored a new credential meanwhile), nothing is marked
    /// and the caller gets `Unavailable`, safe to retry with the new one.
    /// The re-read and `set_status` aren't atomic (the repo has no
    /// compare-and-swap on status), so a reconnect landing between them can
    /// still be marked; the user then reconnects again.
    pub(super) async fn needs_reauth(
        &self,
        user: &MacroUserId,
        id: &ConnectionId,
        version: u64,
    ) -> Error {
        match self.ports.connections.get(user, id).await {
            Ok(row) if row.version != version => return Error::Unavailable,
            Ok(_) => {}
            Err(e) => {
                tracing::warn!(connection = %id.0, error = super::error_kind(&e), "connector.set_status_failed");
                return Error::NeedsReauth(id.clone());
            }
        }
        match self
            .ports
            .connections
            .set_status(user, id, Status::NeedsReauth)
            .await
        {
            Ok(()) => {
                self.ports
                    .events
                    .publish(Event::StatusChanged {
                        user: user.clone(),
                        connection: id.clone(),
                        status: Status::NeedsReauth,
                    })
                    .await;
            }
            Err(e) => {
                tracing::warn!(connection = %id.0, error = super::error_kind(&e), "connector.set_status_failed");
            }
        }
        Error::NeedsReauth(id.clone())
    }
}
