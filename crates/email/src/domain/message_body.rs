//! Current, permission-checked stored bodies for a single email message.
use std::future::Future;

use entity_access::domain::{
    models::{AccessError, ViewAccessLevel},
    ports::EntityAccessService,
};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use uuid::Uuid;

/// Stored body variants and the parent that controls their access.
#[derive(Debug, Clone)]
pub struct MessageBody {
    /// Owning inbox.
    pub link_id: Uuid,
    /// Actual stored parent, never supplied by the caller.
    pub thread_id: Uuid,
    /// Plain-text MIME body.
    pub body_text: Option<String>,
    /// Sanitized HTML MIME body.
    pub body_html_sanitized: Option<String>,
    /// Macro-authored Markdown body.
    pub body_macro: Option<String>,
}

/// Source-body read errors without message content or identity details.
#[derive(Debug, thiserror::Error)]
pub enum MessageBodyError {
    /// Missing, deleted, or inaccessible email.
    #[error("message body not found")]
    NotFound,
    /// A repository or access service failed.
    #[error("message body unavailable")]
    Unavailable,
}

/// A bounded body read and the owning inbox's existing access boundary.
pub trait MessageBodyRepository: Send + Sync {
    /// Read one live row by primary key, rejecting provider-missing tombstones.
    fn message_body(
        &self,
        id: Uuid,
    ) -> impl Future<Output = Result<Option<MessageBody>, Self::BodyError>> + Send;
    /// Resolve ownership or delegation for the one inbox that owns this message.
    fn inbox_is_accessible(
        &self,
        user: MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> impl Future<Output = Result<bool, Self::BodyError>> + Send;
    /// Storage failure type.
    type BodyError: std::error::Error + Send + Sync + 'static;
}

/// Permission-checked body reader consumed by display-only operations.
pub trait MessageBodyReader: Send + Sync {
    /// Require current inbox access or thread view access before exposing content.
    fn get(
        &self,
        user: MacroUserIdStr<'static>,
        id: Uuid,
    ) -> impl Future<Output = Result<MessageBody, MessageBodyError>> + Send;
}

/// Reuses the same owned/delegated-inbox and shared-thread policy as attachment reads.
pub struct MessageBodyService<R, A> {
    repository: R,
    access: A,
}

impl<R, A> MessageBodyService<R, A> {
    /// Compose storage and the existing entity-access service.
    pub fn new(repository: R, access: A) -> Self {
        Self { repository, access }
    }
}

impl<R: MessageBodyRepository, A: EntityAccessService> MessageBodyReader
    for MessageBodyService<R, A>
{
    #[tracing::instrument(name = "email.message_body", skip_all, err, fields(message_id = %id))]
    async fn get(
        &self,
        user: MacroUserIdStr<'static>,
        id: Uuid,
    ) -> Result<MessageBody, MessageBodyError> {
        let body = self
            .repository
            .message_body(id)
            .await
            .map_err(|_| MessageBodyError::Unavailable)?
            .ok_or(MessageBodyError::NotFound)?;
        let accessible = self
            .repository
            .inbox_is_accessible(user.clone(), body.link_id)
            .await
            .map_err(|_| MessageBodyError::Unavailable)?;
        if !accessible {
            self.access
                .generate_entity_access_receipt::<ViewAccessLevel>(
                    &user,
                    None,
                    &body.thread_id.to_string(),
                    EntityType::EmailThread,
                )
                .await
                .map_err(|error| match error {
                    AccessError::Unavailable(_) | AccessError::Internal(_) => {
                        MessageBodyError::Unavailable
                    }
                    _ => MessageBodyError::NotFound,
                })?;
        }
        Ok(body)
    }
}
