//! Thread reads through a share, channel, team or project grant, checked the
//! way the app's thread view checks them.

use super::SharedThreadReads;
use crate::models::{ContactInfo as CoreContact, ParsedMessage as CoreMessage};
use crate::ports::EmailService;
use email_types::service::{address::ContactInfo, label::LabelInfo, message::ParsedMessage};
use entity_access_core::{
    models::{AccessError, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

/// Reads a thread the caller holds a view grant on, without the owner's drafts
/// (the email service drops them for anyone but the owner).
pub struct GrantedThreadReads<'a, Access, Email> {
    /// Resolves the caller's grant on the thread.
    pub access: &'a Access,
    /// Reads the thread page under that grant.
    pub email: &'a Email,
}

impl<Access: EntityAccessService, Email: EmailService> SharedThreadReads
    for GrantedThreadReads<'_, Access, Email>
{
    #[tracing::instrument(
        err,
        skip(self, caller),
        fields(thread_id = %thread_id, granted = tracing::field::Empty, messages = tracing::field::Empty)
    )]
    async fn shared_thread_messages(
        &self,
        caller: &str,
        thread_id: Uuid,
        offset: i64,
        limit: i64,
    ) -> anyhow::Result<Option<Vec<ParsedMessage>>> {
        let span = tracing::Span::current();
        let Ok(user) = MacroUserIdStr::parse_from_str(caller) else {
            span.record("granted", false);
            return Ok(None);
        };
        let receipt = match self
            .access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                &user.into_owned(),
                None,
                &thread_id.to_string(),
                EntityType::EmailThread,
            )
            .await
        {
            Ok(receipt) => receipt,
            Err(
                AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_)
                | AccessError::NotFound(_),
            ) => {
                span.record("granted", false);
                return Ok(None);
            }
            Err(error) => return Err(error.into()),
        };
        span.record("granted", true);
        let messages: Option<Vec<ParsedMessage>> = self
            .email
            .get_thread_parsed(receipt, offset, limit)
            .await?
            .map(|thread| thread.messages.into_iter().map(api_message).collect());
        span.record("messages", messages.as_ref().map_or(0, Vec::len));
        Ok(messages)
    }
}

/// The public messages route's shape for a parsed message.
fn api_message(message: CoreMessage) -> ParsedMessage {
    ParsedMessage {
        draft_generation: message.draft_generation,
        db_id: message.db_id,
        link_id: message.link_id,
        thread_db_id: message.thread_db_id,
        subject: message.subject,
        from: message.from.map(contact),
        to: message.to.into_iter().map(contact).collect(),
        cc: message.cc.into_iter().map(contact).collect(),
        bcc: message.bcc.into_iter().map(contact).collect(),
        labels: message
            .labels
            .into_iter()
            .map(|label| LabelInfo {
                provider_id: label.provider_id,
                name: label.name,
            })
            .collect(),
        body_parsed: message.body_parsed,
        internal_date_ts: message.internal_date_ts,
    }
}

fn contact(contact: CoreContact) -> ContactInfo {
    ContactInfo {
        email: contact.email,
        name: contact.name,
        photo_url: contact.photo_url,
    }
}
