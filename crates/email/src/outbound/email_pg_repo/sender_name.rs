//! IMAP sender names, stored beside the link's engine-reported state.
use super::EmailPgRepo;
use crate::domain::models::{EmailErr, SenderDisplayName, sender_name::InvalidSenderName};
use uuid::Uuid;

/// Only validated names are written, so a stored name that fails to parse is corrupt.
pub(crate) fn stored_sender_name(
    stored: Option<String>,
) -> Result<Option<SenderDisplayName>, InvalidSenderName> {
    Ok(stored
        .as_deref()
        .map(SenderDisplayName::parse)
        .transpose()?
        .flatten())
}

impl EmailPgRepo {
    pub(super) async fn sender_name_for_link(
        &self,
        link_id: Uuid,
    ) -> Result<Option<SenderDisplayName>, EmailErr> {
        let stored = sqlx::query_scalar!(
            r#"SELECT sender_name FROM email_imap_link_state WHERE link_id = $1"#,
            link_id
        )
        .fetch_optional(&self.pool)
        .await
        .map_err(|error| EmailErr::RepoErr(error.into()))?
        .flatten();
        stored_sender_name(stored).map_err(|error| EmailErr::RepoErr(error.into()))
    }
}
