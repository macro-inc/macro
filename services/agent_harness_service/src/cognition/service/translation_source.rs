//! Message-owner access boundaries for display-only translation.
use std::sync::Arc;

use email::domain::message_body::{MessageBodyError, MessageBodyReader};
use entity_access::domain::{models::AccessError, ports::EntityAccessService};
use macro_user_id::user_id::MacroUserIdStr;
use message_translation::domain::{
    TranslationError, TranslationMessage, TranslationSource, source_text,
};
use messages::domain::{
    api::MessageServiceApi, models::MessageParent, ports::MessageError, service::MessageView,
};
use model_entity::EntityType;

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
    ) -> Result<Vec<String>, TranslationError> {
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
                Ok(vec![source_text::markdown_text(&message.content)])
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
                let mut sources = Vec::new();
                if let Some(text) = body.body_text {
                    sources.push(source_text::markdown_text(&text));
                    sources.push(text);
                }
                if let Some(html) = body.body_html_sanitized {
                    sources.push(source_text::html_text(&html));
                }
                if let Some(markdown) = body.body_macro {
                    sources.push(source_text::markdown_text(&markdown));
                }
                Ok(sources)
            }
        }
    }
}
