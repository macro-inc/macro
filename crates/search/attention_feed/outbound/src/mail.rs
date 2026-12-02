//! Email archive through the email domain service.

use email_thread_id::EmailThreadId;
use std::sync::Arc;

use email::domain::ports::EmailService;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

use attention_feed_core::ports::FeedMail;

/// Archives threads through [`EmailService`].
pub struct EmailFeedMail<E> {
    email: Arc<E>,
}

impl<E> EmailFeedMail<E> {
    /// Create the adapter over the email service.
    pub fn new(email: Arc<E>) -> Self {
        Self { email }
    }
}

impl<E> FeedMail for EmailFeedMail<E>
where
    E: EmailService,
{
    async fn set_archived(
        &self,
        user: MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> Result<(), Report> {
        self.email
            .set_thread_archived(user, EmailThreadId::from_uuid(thread_id), archived)
            .await
            .map_err(|error| rootcause::report!("failed to set thread archive state: {error}"))
    }
}
