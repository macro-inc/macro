//! Owner-only server and folder settings adapters.
use super::imap_connection::{ImapConnectionClient, PgImapConnections};
use email::domain::{
    mailbox::{imap_connection::ImapConnectionError, imap_settings::*},
    models::SenderDisplayName,
};
use imap_engine::domain::models::Binding;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

impl ImapSettingsAccessRepository for PgImapConnections {
    async fn settings_access(
        &self,
        link: Uuid,
    ) -> Result<Option<ImapSettingsAccess>, ImapConnectionError> {
        let row = sqlx::query!(
            r#"
            SELECT
                l.macro_id,
                l.provider = 'IMAP' AS "uses_imap!",
                l.is_sync_active
                AND l.disconnect_requested_at IS NULL
                AND l.deleting_at IS NULL AS "active!",
                l.sync_generation,
                l.grant_generation,
                s.sender_name AS "sender_name?"
            FROM
                email_links l
                LEFT JOIN email_imap_link_state s ON s.link_id = l.id
            WHERE
                l.id = $1
            "#,
            link,
        )
        .fetch_optional(&self.0)
        .await
        .map_err(super::imap_connection::failure)?;
        row.map(|row| {
            Ok(ImapSettingsAccess {
                owner: MacroUserIdStr::try_from(row.macro_id)
                    .map_err(|_| ImapConnectionError::Unavailable)?,
                // Only a validated name is ever written; anything else is corrupt.
                sender_name: row
                    .sender_name
                    .as_deref()
                    .map(SenderDisplayName::parse)
                    .transpose()
                    .map_err(|_| ImapConnectionError::Unavailable)?
                    .flatten(),
                uses_imap: row.uses_imap,
                active: row.active,
                binding: Binding {
                    link_id: link,
                    sync_generation: imap_engine::domain::models::SyncGeneration::new(
                        row.sync_generation,
                    ),
                    grant_generation: imap_engine::domain::models::GrantGeneration::new(
                        row.grant_generation,
                    ),
                },
            })
        })
        .transpose()
    }

    async fn set_sender_name(
        &self,
        link: Uuid,
        name: Option<&SenderDisplayName>,
    ) -> Result<(), ImapConnectionError> {
        sqlx::query!(
            r#"
            INSERT INTO email_imap_link_state (link_id, sender_name)
            SELECT
                id,
                $2
            FROM
                email_links
            WHERE
                id = $1
                AND provider = 'IMAP'
            ON CONFLICT (link_id)
                DO UPDATE SET
                    sender_name = EXCLUDED.sender_name
            "#,
            link,
            name.map(SenderDisplayName::as_str),
        )
        .execute(&self.0)
        .await
        .map_err(super::imap_connection::failure)?;
        Ok(())
    }
}

impl ImapSettingsGateway for ImapConnectionClient {
    async fn settings(&self, binding: Binding) -> Result<AccountMailSettings, ImapConnectionError> {
        Ok(self.accounts.mail_settings(binding).await?)
    }
    async fn update_settings(
        &self,
        binding: Binding,
        change: &UpdateFolderSettings,
    ) -> Result<AccountMailSettings, ImapConnectionError> {
        Ok(self
            .accounts
            .update_mail_settings(binding, change.clone())
            .await?)
    }
}
