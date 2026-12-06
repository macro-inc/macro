//! Email archive and the unread Mail count through the email domain service.

use std::sync::Arc;

use email::domain::ports::EmailService;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

use crate::domain::ports::FeedMail;

/// Archives and counts threads through [`EmailService`].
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
    async fn unread_important(&self, user: MacroUserIdStr<'static>) -> Result<u32, Report> {
        self.email
            .count_unread_important_threads(user)
            .await
            .map_err(|error| rootcause::report!("failed to count unread mail: {error}"))
    }

    async fn set_archived(
        &self,
        user: MacroUserIdStr<'static>,
        thread_id: Uuid,
        archived: bool,
    ) -> Result<(), Report> {
        self.email
            .set_thread_archived(user, thread_id, archived)
            .await
            .map_err(|error| rootcause::report!("failed to set thread archive state: {error}"))
    }
}
