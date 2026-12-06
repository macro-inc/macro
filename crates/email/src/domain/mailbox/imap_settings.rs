//! Account-level IMAP configuration is available only to the owner of a current link.
use super::imap_connection::{ImapConnectionError, ImapConnectionService};
use crate::domain::models::{SenderDisplayName, SenderNameChange};
pub use imap_engine::domain::account_settings::{AccountMailSettings, UpdateFolderSettings};
use imap_engine::domain::models::{Binding, Error, FolderId, FolderRole};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use uuid::Uuid;

/// The engine's server and folder settings, plus the sender name Macro keeps.
#[derive(Clone, serde::Serialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct ImapMailboxSettings {
    #[serde(flatten)]
    pub mail: AccountMailSettings,
    /// Name in the From header of outgoing mail. Absent sends from the bare address.
    pub display_name: Option<SenderDisplayName>,
}

/// A partial edit. Folder fields travel together: send all three to replace
/// folder routing at `expectedRevision`, or none to leave it. `displayName`
/// left out keeps the saved name; `null` or a blank string clears it.
#[derive(serde::Deserialize)]
#[cfg_attr(feature = "axum", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct UpdateImapMailboxSettings {
    /// Version returned by the last settings read; required with folder fields.
    pub expected_revision: Option<i64>,
    /// Empty map restores automatic folder routing.
    #[cfg_attr(feature = "axum", schema(value_type = Option<BTreeMap<String, FolderRole>>))]
    pub role_overrides: Option<BTreeMap<FolderId, FolderRole>>,
    /// Empty set re-enables all folders.
    #[cfg_attr(feature = "axum", schema(value_type = Option<BTreeSet<String>>))]
    pub excluded_folder_ids: Option<BTreeSet<FolderId>>,
    /// Sender name: a string sets it, `null` or blank clears it, absent keeps it.
    #[serde(default)]
    #[cfg_attr(feature = "axum", schema(value_type = Option<String>, nullable))]
    pub display_name: SenderNameChange,
}

impl UpdateImapMailboxSettings {
    /// The folder replacement, when the edit has one. Partial folder fields are invalid.
    pub fn folders(&self) -> Result<Option<UpdateFolderSettings>, Error> {
        match (
            self.expected_revision,
            &self.role_overrides,
            &self.excluded_folder_ids,
        ) {
            (None, None, None) => Ok(None),
            (Some(expected_revision), Some(role_overrides), Some(excluded_folder_ids)) => {
                Ok(Some(UpdateFolderSettings {
                    expected_revision,
                    role_overrides: role_overrides.clone(),
                    excluded_folder_ids: excluded_folder_ids.clone(),
                }))
            }
            _ => Err(Error::Invalid),
        }
    }
}

/// Current ownership and lifecycle facts from the mailbox catalog.
pub struct ImapSettingsAccess {
    /// Primary owner of this mailbox.
    pub owner: MacroUserIdStr<'static>,
    /// Whether this link uses the IMAP engine.
    pub uses_imap: bool,
    /// The link is active and has no removal request.
    pub active: bool,
    /// Current sync and grant generations.
    pub binding: Binding,
    /// Saved sender name.
    pub sender_name: Option<SenderDisplayName>,
}

impl ImapSettingsAccess {
    fn authorize(self, actor: &MacroUserIdStr<'_>) -> Result<Self, ImapConnectionError> {
        if self.owner.as_ref() == actor.as_ref() && self.uses_imap && self.active {
            Ok(self)
        } else {
            Err(Error::NotFound.into())
        }
    }
}

/// Read authoritative ownership facts even when an inbox is shared with another user.
pub trait ImapSettingsAccessRepository: Send + Sync {
    fn settings_access(
        &self,
        link: Uuid,
    ) -> impl Future<Output = Result<Option<ImapSettingsAccess>, ImapConnectionError>> + Send;
    /// Save or clear the sender name of an IMAP link.
    fn set_sender_name(
        &self,
        link: Uuid,
        name: Option<&SenderDisplayName>,
    ) -> impl Future<Output = Result<(), ImapConnectionError>> + Send;
}

/// Call the engine using the exact binding approved by the email domain.
pub trait ImapSettingsGateway: Send + Sync {
    fn settings(
        &self,
        binding: Binding,
    ) -> impl Future<Output = Result<AccountMailSettings, ImapConnectionError>> + Send;
    fn update_settings(
        &self,
        binding: Binding,
        change: &UpdateFolderSettings,
    ) -> impl Future<Output = Result<AccountMailSettings, ImapConnectionError>> + Send;
}

impl<R: ImapSettingsAccessRepository, G: ImapSettingsGateway, F> ImapConnectionService<R, G, F> {
    async fn owner_access(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
    ) -> Result<ImapSettingsAccess, ImapConnectionError> {
        self.repository
            .settings_access(link)
            .await?
            .ok_or(Error::NotFound)?
            .authorize(actor)
    }
    /// Read sanitized setup, routing and the sender name for an owned mailbox.
    pub async fn mail_settings(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
    ) -> Result<ImapMailboxSettings, ImapConnectionError> {
        let access = self.owner_access(actor, link).await?;
        Ok(ImapMailboxSettings {
            mail: self.gateway.settings(access.binding).await?,
            display_name: access.sender_name,
        })
    }
    /// Apply a partial edit. Folder routing is optimistic at its revision; the
    /// name is last-writer-wins. Credential fields are absent from the input type.
    pub async fn edit_mail_settings(
        &self,
        actor: &MacroUserIdStr<'_>,
        link: Uuid,
        change: &UpdateImapMailboxSettings,
    ) -> Result<ImapMailboxSettings, ImapConnectionError> {
        let folders = change.folders()?;
        let access = self.owner_access(actor, link).await?;
        let mail = match &folders {
            Some(folders) => {
                self.gateway
                    .update_settings(access.binding, folders)
                    .await?
            }
            None => self.gateway.settings(access.binding).await?,
        };
        let display_name = match &change.display_name {
            SenderNameChange::Keep => access.sender_name,
            SenderNameChange::Clear => {
                self.repository.set_sender_name(link, None).await?;
                None
            }
            SenderNameChange::Set(name) => {
                self.repository.set_sender_name(link, Some(name)).await?;
                Some(name.clone())
            }
        };
        Ok(ImapMailboxSettings { mail, display_name })
    }
}

#[cfg(test)]
mod test;
