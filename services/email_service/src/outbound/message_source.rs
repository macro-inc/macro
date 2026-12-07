//! Provider downloads of a message's original RFC 822 source.
use super::email_api::GmailApi;
use email_api_client_core::{
    models::{EmailApiError, MailboxAccess, ProviderId},
    ports::{
        MailboxContentReader, MailboxTokenSource, ProviderRateLimiter, ScopedMailboxRepository,
    },
    service::mailbox::MailboxApiService,
};
use email_types::service::link::UserProvider;
use {
    email_core::draft_attachments::AttachmentError, email_core::message_source::MessageSourceBytes,
    email_core::message_source::MessageSourceRecord,
};

pub struct ProviderMessageSource<R, T, L> {
    pub gmail: GmailApi,
    pub imap: super::email_api::imap::ImapMailboxGateway,
    pub outlook: MailboxApiService<R, T, L>,
}
impl<R, T, L> MessageSourceBytes for ProviderMessageSource<R, T, L>
where
    R: MailboxContentReader + ScopedMailboxRepository,
    T: MailboxTokenSource,
    L: ProviderRateLimiter,
{
    async fn bytes(&self, record: &MessageSourceRecord) -> Result<Vec<u8>, AttachmentError> {
        match record.link.provider {
            UserProvider::Gmail => self
                .gmail
                .get_raw_message(record.link.id, &record.message_provider_id)
                .await
                .map_err(provider_error),
            UserProvider::Imap => self
                .imap
                .mime(record.mailbox, &record.message_provider_id)
                .await
                .map_err(provider_error),
            UserProvider::Outlook => {
                let message = ProviderId::new(record.message_provider_id.clone())
                    .map_err(|_| AttachmentError::NotFound)?;
                self.outlook
                    .mime(
                        MailboxAccess {
                            link_id: record.mailbox.link_id,
                            sync_generation: record.mailbox.sync_generation,
                            grant_generation: record.mailbox.grant_generation,
                        },
                        &message,
                    )
                    .await
                    .map_err(provider_error)
            }
        }
    }
}
fn provider_error(error: EmailApiError) -> AttachmentError {
    match error {
        EmailApiError::NotFound => AttachmentError::NotFound,
        EmailApiError::AuthRequired => AttachmentError::Reauthorization,
        EmailApiError::Forbidden => AttachmentError::Forbidden,
        EmailApiError::RateLimited { retry_after, .. } => {
            AttachmentError::RateLimited { retry_after }
        }
        EmailApiError::ContentTooLarge => AttachmentError::ContentTooLarge,
        EmailApiError::Conflict
        | EmailApiError::OutdatedCursor
        | EmailApiError::Transient { .. }
        | EmailApiError::CredentialsUnavailable { .. }
        | EmailApiError::Permanent { .. }
        | EmailApiError::SendRejected { .. } => AttachmentError::Infrastructure,
    }
}

#[cfg(test)]
mod test;
