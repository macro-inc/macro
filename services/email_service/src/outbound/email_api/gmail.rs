//! Gmail attachment access through the composed API gateway.
use super::{EmailServiceTokenSource, RedisGmailRequestGate};
use email_api_client_core::service::EmailApiClientServiceImpl;
use email_api_client_outbound::GmailApiClientRepository;

/// Gmail API service composed with email-service infrastructure adapters.
pub type GmailApi = EmailApiClientServiceImpl<
    GmailApiClientRepository,
    EmailServiceTokenSource,
    RedisGmailRequestGate,
>;

pub struct GmailAttachmentGateway(pub GmailApi);

impl email_core::mailbox::projection::MailboxAttachmentAccess for GmailAttachmentGateway {
    async fn download(
        &self,
        provider: email_types::service::link::UserProvider,
        mailbox: email_core::mailbox::MailboxKey,
        message_id: &str,
        attachment_id: &str,
    ) -> Result<Vec<u8>, email_core::mailbox::MailboxError> {
        if provider != email_types::service::link::UserProvider::Gmail {
            return Err(email_core::mailbox::MailboxError::Stale);
        }
        self.0
            .get_attachment(mailbox.link_id, message_id, attachment_id)
            .await
            .map_err(email_core::mailbox::MailboxError::Provider)
    }
}
