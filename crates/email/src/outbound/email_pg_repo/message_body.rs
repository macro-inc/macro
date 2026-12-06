use super::EmailPgRepo;
use crate::domain::message_body::{MessageBody, MessageBodyRepository};
use uuid::Uuid;

impl MessageBodyRepository for EmailPgRepo {
    type BodyError = sqlx::Error;

    async fn inbox_is_accessible(
        &self,
        user: macro_user_id::user_id::MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> Result<bool, Self::BodyError> {
        Ok(!super::link::inbox_ids_among(&self.pool, user, &[link_id])
            .await?
            .is_empty())
    }

    #[tracing::instrument(name = "email.message_body.read", skip_all, err, fields(message_id = %id))]
    async fn message_body(&self, id: Uuid) -> Result<Option<MessageBody>, Self::BodyError> {
        sqlx::query_as!(
            MessageBody,
            r#"
            SELECT link_id, thread_id, body_text, body_html_sanitized, body_macro
            FROM email_messages
            WHERE id = $1
              AND NOT COALESCE((mailbox_state->>'provider_missing')::boolean, false)
            "#,
            id
        )
        .fetch_optional(&self.pool)
        .await
    }
}
