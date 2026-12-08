use contacts_core::ports::{ContactListIngress, ContactsIngress};
use email_api_client_core::{
    models::{EmailApiError, MailboxAccess, TokenError, TokenFreshness},
    ports::MailboxTokenSource,
};
use email_core::mailbox::{MailboxError, health::*};
use email_links_core::ports::InboxDirectory;
use email_types::service::{
    link::{Link, UserProvider},
    pubsub::{LinkManagerMessage, LinkManagerSender},
};
use macro_event_broker_core::MacroEventBroker;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

pub struct PgInboxHealth {
    pub db: sqlx::PgPool,
    pub redis: crate::util::redis::RedisClient,
    pub queue: sqs_client::SQS,
}
impl InboxHealthRepository for PgInboxHealth {
    async fn accessible(&self, actor: &MacroUserIdStr<'_>) -> Result<Vec<Link>, MailboxError> {
        email_links_outbound::PgEmailLinks::new(self.db.clone())
            .accessible_inboxes(actor.as_ref())
            .await
            .map_err(|_| MailboxError::Persistence)
    }
    async fn binding(&self, link_id: Uuid) -> Result<Option<InboxHealthBinding>, MailboxError> {
        let Some(row) = sqlx::query!(r#"SELECT id,macro_id,fusionauth_user_id,email_address,provider::text AS "provider!",
            is_sync_active,is_primary,needs_reauth,last_sync_error_at,created_at,updated_at,sync_generation,grant_generation
            FROM email_links WHERE id=$1"#,link_id).fetch_optional(&self.db).await.map_err(|_|MailboxError::Persistence)? else {return Ok(None)};
        let link = Link {
            id: row.id,
            macro_id: MacroUserIdStr::try_from(row.macro_id)
                .map_err(|_| MailboxError::Persistence)?,
            fusionauth_user_id: row.fusionauth_user_id,
            email_address: macro_user_id::email::EmailStr::try_from(row.email_address)
                .map_err(|_| MailboxError::Persistence)?,
            provider: match row.provider.as_str() {
                "GMAIL" => UserProvider::Gmail,
                "OUTLOOK" => UserProvider::Outlook,
                "IMAP" => UserProvider::Imap,
                _ => return Err(MailboxError::Persistence),
            },
            is_sync_active: row.is_sync_active,
            is_primary: row.is_primary,
            needs_reauth: row.needs_reauth,
            last_sync_error_at: row.last_sync_error_at,
            created_at: row.created_at,
            updated_at: row.updated_at,
        };
        Ok(Some(InboxHealthBinding {
            link,
            grant_generation: row.grant_generation,
            sync_generation: row.sync_generation,
        }))
    }
    async fn begin_probe(&self, link: Uuid) -> bool {
        self.redis
            .try_begin_health_probe(link, std::time::Duration::from_secs(15 * 60))
            .await
    }
    async fn enqueue_probe(&self, link: Uuid) -> Result<(), MailboxError> {
        let result = self
            .queue
            .enqueue_link_manager_notification(
                LinkManagerMessage::HealthCheck { link_id: link },
                LinkManagerSender::Event,
            )
            .await;
        if result.is_err() {
            self.redis.cancel_health_probe(link).await;
        }
        result.map_err(|_| MailboxError::Persistence)
    }
    async fn wake_streams(&self, binding: &InboxHealthBinding) -> Result<(), MailboxError> {
        wake_bound_streams(
            &self.db,
            binding.link.id,
            binding.grant_generation,
            binding.sync_generation,
        )
        .await
    }
}

pub struct ProviderInboxHealth<T, B, C> {
    pub gmail: crate::outbound::email_api::GmailApi,
    pub imap: super::email_api::imap::ImapMailboxGateway,
    pub outlook: T,
    pub db: sqlx::PgPool,
    pub queue: sqs_client::SQS,
    pub broker: B,
    pub contacts: std::sync::Arc<C>,
}
impl<T: MailboxTokenSource, B: MacroEventBroker, C: ContactsIngress + ContactListIngress>
    InboxHealthGateway for ProviderInboxHealth<T, B, C>
{
    async fn acquire(
        &self,
        binding: &InboxHealthBinding,
        freshness: TokenFreshness,
    ) -> Result<(), EmailApiError> {
        match binding.link.provider {
            UserProvider::Gmail => self
                .gmail
                .get_access_token(binding.link.id, freshness)
                .await
                .map(|_| ()),
            UserProvider::Imap => {
                use email_core::mailbox::{MailboxGateway, MailboxKey};
                self.imap
                    .folders(MailboxKey {
                        link_id: binding.link.id,
                        sync_generation: binding.sync_generation,
                        grant_generation: binding.grant_generation,
                    })
                    .await
                    .map(|_| ())
            }
            UserProvider::Outlook => self
                .outlook
                .access_token(
                    MailboxAccess {
                        link_id: binding.link.id,
                        grant_generation: binding.grant_generation,
                        sync_generation: binding.sync_generation,
                    },
                    freshness,
                )
                .await
                .map(|_| ())
                .map_err(|error| match error {
                    TokenError::ReauthRequired => EmailApiError::AuthRequired,
                    _ => EmailApiError::Transient {
                        message: "Microsoft token health is temporarily unavailable".into(),
                    },
                }),
        }
    }
    async fn renew_gmail_watch(
        &self,
        link: &Link,
        freshness: TokenFreshness,
    ) -> Result<(), EmailApiError> {
        match freshness {
            TokenFreshness::Cached => self.gmail.register_subscription(link.id).await,
            TokenFreshness::Fresh => self.gmail.register_subscription_without_cache(link).await,
        }
        .map(|_| ())
    }
    async fn sync_gmail_contacts(&self, link: &Link) -> Result<(), MailboxError> {
        crate::util::sync_contacts::sync_contacts(
            link,
            &self.db,
            &self.gmail,
            &self.queue,
            &self.broker,
            &*self.contacts,
        )
        .await
        .map_err(|_| MailboxError::Persistence)
    }
}

#[cfg(test)]
mod test;

async fn wake_bound_streams(
    db: &sqlx::PgPool,
    link: Uuid,
    grant_generation: i64,
    sync_generation: i64,
) -> Result<(), MailboxError> {
    sqlx::query!(
        r#"
        UPDATE
            email_sync_streams s
        SET
            next_run_at = GREATEST(LEAST(s.next_run_at, now()), s.provider_retry_at)
        FROM
            email_links l
        WHERE
            l.id = $1
            AND l.grant_generation = $2
            AND l.sync_generation = $3
            AND l.is_sync_active
            AND s.link_id = l.id
            AND s.generation = l.sync_generation
        "#,
        link,
        grant_generation,
        sync_generation,
    )
    .execute(db)
    .await
    .map_err(|_| MailboxError::Persistence)?;
    Ok(())
}
