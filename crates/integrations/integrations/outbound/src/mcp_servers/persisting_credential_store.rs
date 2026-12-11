//! Write-through OAuth credential store for MCP connections.
//!
//! See [`PersistingCredentialStore`].

use crate::mcp_servers::models::{McpServerRecord, StoredCredentials};
use crate::mcp_servers::store::McpServerStore;
use oauth2::TokenResponse as _;
use rmcp::transport::auth::{AuthError, CredentialStore, InMemoryCredentialStore};
use std::sync::Arc;

#[cfg(test)]
mod test;

/// An rmcp [`CredentialStore`] that serves reads from memory and persists
/// every write back to the [`McpServerStore`].
///
/// Providers such as Linear rotate refresh tokens on every refresh: the
/// moment a new token pair is issued, the previous refresh token is
/// invalidated. rmcp refreshes lazily and writes the new credentials to its
/// credential store; when that store is purely in-memory, the rotated grant
/// is dropped at the end of the request and every subsequent connection
/// retries the invalidated grant still sitting in the database, forcing the
/// user to re-authorize roughly every access-token lifetime. Writing saves
/// through to the persistent store keeps the database in sync with the
/// authorization server.
pub struct PersistingCredentialStore<S> {
    inner: InMemoryCredentialStore,
    server_store: Arc<S>,
    record: McpServerRecord,
}

impl<S> PersistingCredentialStore<S> {
    /// Create a store for `record` that persists updates via `server_store`.
    ///
    /// The store starts empty; seed it with the record's current credentials
    /// via [`PersistingCredentialStore::seed`] before handing it to rmcp.
    pub fn new(record: McpServerRecord, server_store: Arc<S>) -> Self {
        Self {
            inner: InMemoryCredentialStore::new(),
            server_store,
            record,
        }
    }

    /// Seed the in-memory store without persisting.
    ///
    /// Used to load the already-persisted credentials into a fresh connection
    /// without triggering a redundant write back to the database.
    pub async fn seed(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        self.inner.save(credentials).await
    }
}

#[async_trait::async_trait]
impl<S> CredentialStore for PersistingCredentialStore<S>
where
    S: McpServerStore,
{
    async fn load(&self) -> Result<Option<StoredCredentials>, AuthError> {
        self.inner.load().await
    }

    async fn save(&self, credentials: StoredCredentials) -> Result<(), AuthError> {
        self.inner.save(credentials.clone()).await?;

        let mut record = self.record.clone();
        record.credentials = Some(credentials);
        if let Err(error) = self.server_store.save(&record).await {
            // The in-memory credentials stay usable for the remainder of
            // this connection. A failed persist only means the next
            // connection refreshes again (or, if the provider rotated
            // grants, requires re-authorization), so log and continue.
            tracing::error!(
                server = %record.server_name,
                error = ?error,
                "failed to persist refreshed MCP credentials"
            );
        }
        Ok(())
    }

    /// The server refused the refresh token (`invalid_grant`): drop it from
    /// the row, so later calls answer "authorization required" without
    /// asking the server again.
    async fn on_refresh_token_rejected(
        &self,
        credentials: &StoredCredentials,
    ) -> Result<(), AuthError> {
        forget_refresh_token(&*self.server_store, &self.record, credentials)
            .await
            .map(|_| ())
            .map_err(|error| AuthError::CredentialStoreError(format!("{error:?}")))
    }

    async fn clear(&self) -> Result<(), AuthError> {
        // Session-local only: never drop the persisted credentials.
        self.inner.clear().await
    }
}

/// Drop the refresh token from `record`'s row when the row still holds the
/// grant `refused` (the same client and refresh token), so the grant reads
/// as dead ([`crate::mcp_servers::server_rows::grant`]) and no one refreshes
/// it again. A row whose grant has since been replaced (a concurrent
/// refresh rotated it, or the owner signed in again) is left alone. Whether
/// the row was changed.
pub(crate) async fn forget_refresh_token<S: McpServerStore>(
    store: &S,
    record: &McpServerRecord,
    refused: &StoredCredentials,
) -> Result<bool, S::Err> {
    let Some(mut current) = store.load(&record.user_id, &record.url).await? else {
        return Ok(false);
    };
    let Some(token) = current
        .credentials
        .as_mut()
        .filter(|held| held.client_id == refused.client_id)
        .and_then(|held| held.token_response.as_mut())
    else {
        return Ok(false);
    };
    let refused_secret = refused
        .token_response
        .as_ref()
        .and_then(|refused| refused.refresh_token())
        .map(|refresh| refresh.secret());
    let held_secret = token.refresh_token().map(|refresh| refresh.secret());
    if held_secret.is_none() || held_secret != refused_secret {
        return Ok(false);
    }
    token.set_refresh_token(None);
    store.save(&current).await?;
    Ok(true)
}
