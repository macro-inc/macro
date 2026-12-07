//! Message-owner access boundaries for display-only translation.
use std::sync::Arc;

use email_core::message_body::{MessageBodyError, MessageBodyReader};
use entity_access_core::{models::AccessError, ports::EntityAccessService};
use entity_kind::EntityType;
use macro_user_id::user_id::MacroUserIdStr;
use message_translation_core::{
    ContentFormat, StoredContent, TranslationError, TranslationMessage, TranslationSource,
};
use messages_core::{
    api::MessageServiceApi, models::MessageParent, ports::MessageError, service::MessageView,
};

pub(crate) struct AuthorizedTranslationSource<E, A> {
    pub messages: Arc<dyn MessageServiceApi>,
    pub emails: E,
    pub access: Arc<A>,
}

fn message_error(error: MessageError) -> TranslationError {
    match error {
        MessageError::Repository(_) => TranslationError::Source,
        _ => TranslationError::NotFound,
    }
}

fn access_error(error: AccessError) -> TranslationError {
    match error {
        AccessError::Unavailable(_) | AccessError::Internal(_) => TranslationError::Source,
        _ => TranslationError::NotFound,
    }
}

#[async_trait::async_trait]
impl<E: MessageBodyReader, A: EntityAccessService> TranslationSource
    for AuthorizedTranslationSource<E, A>
{
    async fn load(
        &self,
        user: MacroUserIdStr<'static>,
        message: &TranslationMessage,
    ) -> Result<StoredContent, TranslationError> {
        match message {
            TranslationMessage::Channel { id } => {
                let Some(MessageParent::Channel(parent)) =
                    self.messages.parent_of(*id).await.map_err(message_error)?
                else {
                    return Err(TranslationError::NotFound);
                };
                let access = self
                    .access
                    .generate_entity_access_receipt::<MessageView>(
                        &user,
                        None,
                        &parent.to_string(),
                        EntityType::Channel,
                    )
                    .await
                    .map_err(access_error)?;
                let message = self
                    .messages
                    .get(access, *id)
                    .await
                    .map_err(message_error)?;
                if message.deleted_at.is_some() {
                    return Err(TranslationError::NotFound);
                }
                Ok(StoredContent {
                    format: ContentFormat::Markdown,
                    content: message.content,
                })
            }
            TranslationMessage::Email { id } => {
                let body = self
                    .emails
                    .get(user, *id)
                    .await
                    .map_err(|error| match error {
                        MessageBodyError::NotFound => TranslationError::NotFound,
                        MessageBodyError::Unavailable => TranslationError::Source,
                    })?;
                // The same representation the email view renders by default.
                match (body.body_macro, body.body_html_sanitized, body.body_text) {
                    (Some(markdown), _, _) => Ok(StoredContent {
                        format: ContentFormat::Markdown,
                        content: markdown,
                    }),
                    (None, Some(html), _) => Ok(StoredContent {
                        format: ContentFormat::Html,
                        content: html,
                    }),
                    (None, None, Some(text)) => Ok(StoredContent {
                        format: ContentFormat::Markdown,
                        content: text,
                    }),
                    (None, None, None) => Err(TranslationError::NotFound),
                }
            }
        }
    }
}
