//! Per-inbox state the email service keeps beside an inbox: its settings and
//! its contacts sync tokens, each one row keyed by the inbox's `link_id`.
#![deny(missing_docs)]

use email_types::service::settings::{Settings, SettingsPatch};
use email_types::service::sync_token::SyncTokens;
use std::future::Future;
use uuid::Uuid;

/// Writes an inbox's email settings.
pub trait InboxSettingsStore: Send + Sync {
    /// Why a write failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Applies `patch` and returns the settings it leaves. A field the patch
    /// leaves `None` keeps its value; an inbox with no settings yet gets
    /// signatures off on replies and forwards, no signature, and read
    /// receipts on for each field the patch omits.
    fn patch_settings(
        &self,
        patch: SettingsPatch,
    ) -> impl Future<Output = Result<Settings, Self::Err>> + Send;
}

/// Reads and writes an inbox's contacts sync tokens.
pub trait SyncTokenStore: Send + Sync {
    /// Why a read or write failed.
    type Err: std::error::Error + Send + Sync + 'static;

    /// The inbox's sync tokens, or `None` before its first contacts sync.
    fn get_sync_tokens_by_link_id(
        &self,
        link_id: Uuid,
    ) -> impl Future<Output = Result<Option<SyncTokens>, Self::Err>> + Send;

    /// Stores `sync_tokens` for its inbox, replacing both tokens.
    fn insert_sync_tokens(
        &self,
        sync_tokens: SyncTokens,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;
}
