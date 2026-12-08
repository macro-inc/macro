//! The Postgres store behind `email_inbox_state_core`'s ports.
#![deny(missing_docs)]

mod settings;
mod sync_tokens;

use email_inbox_state_core::{InboxSettingsStore, SyncTokenStore};
use email_types::service::settings::{Settings, SettingsPatch};
use email_types::service::sync_token::SyncTokens;
use sqlx::PgPool;
use uuid::Uuid;

/// A failed read or write of the store.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The database refused or failed the query.
    #[error("{0}")]
    Internal(rootcause::Report),
}

impl From<sqlx::Error> for Error {
    fn from(error: sqlx::Error) -> Self {
        Self::Internal(rootcause::Report::new(error).into_dynamic())
    }
}

/// Stores per-inbox state in `email_settings` and `email_sync_tokens`.
#[derive(Clone, Debug)]
pub struct PgInboxState {
    pool: PgPool,
}

impl PgInboxState {
    /// A store over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl InboxSettingsStore for PgInboxState {
    type Err = Error;

    async fn patch_settings(&self, patch: SettingsPatch) -> Result<Settings, Self::Err> {
        Ok(settings::patch_settings(&self.pool, patch).await?)
    }
}

impl SyncTokenStore for PgInboxState {
    type Err = Error;

    async fn get_sync_tokens_by_link_id(
        &self,
        link_id: Uuid,
    ) -> Result<Option<SyncTokens>, Self::Err> {
        Ok(sync_tokens::get_sync_tokens_by_link_id(&self.pool, link_id).await?)
    }

    async fn insert_sync_tokens(&self, sync_tokens: SyncTokens) -> Result<(), Self::Err> {
        Ok(sync_tokens::insert_sync_tokens(&self.pool, sync_tokens).await?)
    }
}
