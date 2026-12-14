use super::*;
use email_core::inbox_link_completion::LinkCompletionDigest;
use email_links_core::ports::{LinkReads, LinkWrites};
use macro_user_id::user_id::MacroUserIdStr;

pub struct PgConnectionLinks<R> {
    pub db: sqlx::PgPool,
    pub lookup: R,
}

impl<R: ConnectionLinkLookup> ConnectionLinks for PgConnectionLinks<R> {
    type Err = InboxPersistenceError;

    async fn attempt(&self, id: Uuid) -> Result<GoogleConnectionAttempt, Self::Err> {
        let attempt =
            macro_db_client::in_progress_user_link::get_in_progress_user_link(&self.db, &id)
                .await?;
        Ok(GoogleConnectionAttempt {
            provider: attempt.email_provider,
            owner: attempt.macro_user_id,
            email: attempt.linked_email,
            completion: attempt
                .completion_digest
                .as_deref()
                .and_then(LinkCompletionDigest::from_stored),
            requested_scopes: attempt.requested_google_scopes,
            granted_scopes: attempt.granted_google_scopes,
        })
    }

    async fn account_for_email(&self, email: &str) -> Result<Option<String>, Self::Err> {
        match macro_db_client::user::get::get_user_id_by_email(self.db.clone(), email).await {
            Ok(id) => Ok(Some(id)),
            Err(sqlx::Error::RowNotFound) => Ok(None),
            Err(error) => Err(anyhow::Error::from(error).into()),
        }
    }

    async fn link_for_email(&self, email: &str) -> Result<Option<Link>, Self::Err> {
        Ok(email_links_outbound::PgEmailLinks::new(self.db.clone())
            .link_by_email(email, email_types::service::link::UserProvider::Gmail)
            .await?)
    }

    async fn link_for_identity(
        &self,
        owner: &str,
        actor: MacroUserIdStr<'static>,
    ) -> Result<Option<Uuid>, Self::Err> {
        Ok(self
            .lookup
            .by_identity(owner, actor)
            .await
            .map_err(anyhow::Error::new)?)
    }

    async fn link_for_grant(&self, owner: &str, email: &str) -> Result<Option<Uuid>, Self::Err> {
        Ok(self
            .lookup
            .by_grant(owner, email)
            .await
            .map_err(anyhow::Error::new)?)
    }

    async fn account_fusion_id(&self, email: &str) -> Result<Option<Uuid>, Self::Err> {
        macro_db_client::user::get::get_macro_user_id_by_email(&self.db, email)
            .await
            .map_err(|error| anyhow::Error::from(error).into())
    }

    async fn link_departing(&self, link: Uuid) -> Result<bool, Self::Err> {
        let departing = sqlx::query_scalar!(
            r#"SELECT (l.disconnect_requested_at IS NOT NULL OR l.deleting_at IS NOT NULL
                OR NOT EXISTS(SELECT 1 FROM "User" u WHERE u.id = l.macro_id)) AS "departing!"
            FROM email_links l WHERE l.id = $1"#,
            link
        )
        .fetch_optional(&self.db)
        .await
        .map_err(anyhow::Error::from)?;
        // A purge deletes the row last, so a link gone since it was read was
        // departing.
        Ok(departing.unwrap_or(true))
    }

    async fn set_credential_owner(&self, link: Uuid, owner: &str) -> Result<(), Self::Err> {
        Ok(email_links_outbound::PgEmailLinks::new(self.db.clone())
            .update_fusionauth_user_id(link, owner)
            .await?)
    }

    async fn cleanup_attempt(&self, link_id: Uuid, owner: &str) {
        macro_db_client::in_progress_user_link::discard_owned_in_progress_user_link(&self.db, link_id, owner)
            .await
            .inspect_err(|del_err| {
                tracing::warn!(error = ?del_err, ?link_id, "Failed to clean up in_progress_user_link after failed init");
            })
            .ok();
    }
}
