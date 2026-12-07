//! The single-flight refresh the call pipeline and the housekeeping sweep
//! share, and what a revoked grant does to its connection.
//!
//! One refresh per connection at a time: the refresher runs behind
//! `RefreshLock`, after re-reading the row. If the row's version moved while
//! this request waited, someone else refreshed, and their credential is used
//! instead: with rotating refresh tokens a second refresh would spend a token
//! that is already spent and look like a revocation. The new credential is
//! saved with a compare-and-swap on the version read.

use tracing::Instrument;

use super::ConnectorService;
use crate::conventions::with_issuing_client;
use crate::model::{
    ConnectionId, Credential, Error, Event, MacroUserId, Result, Status, StoredConnection,
};
use crate::provider::{ProviderSpec, Refreshed};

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
    /// the grant is gone or the spec can't refresh; any other error changes
    /// nothing.
    pub(super) async fn refresh(
        &self,
        spec: &ProviderSpec,
        read: &StoredConnection,
        version: u64,
        old: &Credential,
    ) -> Result<Fresh> {
        let user = &read.connection.user;
        let id = &read.connection.id;
        let span = tracing::info_span!(
            "connector.refresh",
            connection = %id.0,
            provider = %read.connection.provider.0,
            outcome = tracing::field::Empty,
        );
        let res = async {
            let Some(refresher) = &spec.refresher else {
                return Err(self.needs_reauth(user, id, version).await);
            };
            let _guard = self.ports.refresh_lock.acquire(id).await?;
            let latest = self.ports.connections.get(user, id).await?;
            if latest.connection.status == Status::NeedsReauth {
                // A racing refresh found the grant revoked.
                return Err(Error::NeedsReauth(id.clone()));
            }
            if latest.version != version {
                let credential = self.open(&latest).await?;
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
                        .swap_sealed(user, id, version, sealed, new.expires_at())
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
                Ok(Refreshed::Revoked) | Err(Error::NeedsReauth(_)) => {
                    Err(self.needs_reauth(user, id, version).await)
                }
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
            Err(_) => "failed",
        };
        span.record("outcome", outcome);
        res
    }

    /// Opens a row's credential. A credential that doesn't open can't be
    /// used: the user has to connect again (`NeedsReauth`). The row is left
    /// as it is, since a vault outage is not a revocation.
    pub(super) async fn open(&self, row: &StoredConnection) -> Result<Credential> {
        let (user, id) = (&row.connection.user, &row.connection.id);
        self.ports
            .vault
            .open(user, id, &row.sealed)
            .await
            .map_err(|e| {
                tracing::warn!(connection = %id.0, error = super::error_kind(&e), "connector.vault_open_failed");
                Error::NeedsReauth(id.clone())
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
