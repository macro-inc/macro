//! Thread reads through a share, channel, team or project grant, checked the
//! way the app's thread view checks them.

use email_core::message_reads::SharedThreadReads;
use email_core::models::{ContactInfo as CoreContact, ParsedMessage as CoreMessage};
use email_core::ports::EmailService;
use email_types::service::{address::ContactInfo, label::LabelInfo, message::ParsedMessage};
use entity_access_core::{
    models::{Entity, EntityAccessReceipt, EntityPermission, EntityType, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use uuid::Uuid;

/// Reads a thread the caller holds a view grant on, without the owner's drafts
/// (the email service drops them for anyone but the owner).
pub struct GrantedThreadReads<'a, Access, Email> {
    pub access: &'a Access,
    pub email: &'a Email,
}

impl<Access: EntityAccessService, Email: EmailService> SharedThreadReads
    for GrantedThreadReads<'_, Access, Email>
{
    #[tracing::instrument(err, skip(self, caller), fields(thread_id = %thread_id))]
    async fn shared_thread_messages(
        &self,
        caller: &str,
        thread_id: Uuid,
        offset: i64,
        limit: i64,
    ) -> anyhow::Result<Option<Vec<ParsedMessage>>> {
        let Ok(user) = MacroUserIdStr::parse_from_str(caller) else {
            return Ok(None);
        };
        let user = user.into_owned();
        let entity_id = thread_id.to_string();
        let Some(access_level) = self
            .access
            .get_access_level(Some(&user), &entity_id, EntityType::EmailThread)
            .await?
        else {
            return Ok(None);
        };
        let receipt = EntityAccessReceipt::<ViewAccessLevel>::try_new_authenticated_user(
            user,
            Entity {
                entity_id,
                entity_type: EntityType::EmailThread,
            },
            EntityPermission::AccessLevel { access_level },
        )?;
        let thread = self.email.get_thread_parsed(receipt, offset, limit).await?;
        Ok(thread.map(|thread| thread.messages.into_iter().map(api_message).collect()))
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
