//! A user's account-wide opt-outs: muting every notification, and
//! unsubscribing their own email address from notification email.
//!
//! These differ from [`crate::item_preferences`], which silence one item.
//! A user can only opt themselves out: every write is keyed by the
//! authenticated user, never by a caller-supplied id or address.

use macro_user_id::{email::Email, lowercased::Lowercase, user_id::MacroUserIdStr};
use rootcause::Report;
use std::future::Future;

/// Persistence of account-wide opt-outs.
pub trait OptOutRepository: Send + Sync {
    /// Mute every notification for this user. Muting twice keeps one mute.
    fn mute_all(&self, user: MacroUserIdStr<'_>)
    -> impl Future<Output = Result<(), Report>> + Send;

    /// Lift this user's mute on every notification; a user who isn't muted
    /// stays unmuted.
    fn unmute_all(
        &self,
        user: MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Report>> + Send;

    /// Record that this lowercase address is unsubscribed from notification
    /// email. Unsubscribing twice keeps one record.
    fn unsubscribe_email(
        &self,
        email: Email<Lowercase<'_>>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Applies a user's own account-wide opt-outs.
#[derive(Clone)]
pub struct OptOutService<R> {
    repository: R,
}

impl<R: OptOutRepository> OptOutService<R> {
    /// Construct with the owning repository.
    pub fn new(repository: R) -> Self {
        Self { repository }
    }

    /// Mute every notification for the authenticated user. Item mutes and
    /// snoozes are left as they are.
    #[tracing::instrument(skip_all, err)]
    pub async fn mute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        self.repository.mute_all(user).await
    }

    /// Lift the authenticated user's mute on every notification. Items they
    /// muted one by one stay muted.
    #[tracing::instrument(skip_all, err)]
    pub async fn unmute_all(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        self.repository.unmute_all(user).await
    }

    /// Unsubscribe the authenticated user's own email address, lowercased,
    /// from notification email.
    #[tracing::instrument(skip_all, err)]
    pub async fn unsubscribe_email(&self, user: MacroUserIdStr<'_>) -> Result<(), Report> {
        self.repository
            .unsubscribe_email(user.email_part().lowercase())
            .await
    }
}

#[cfg(test)]
mod test;
