//! Delivers the in-process engine's durable wakeups to the email domain.
use email::{
    domain::mailbox::{
        MailboxError,
        imap_notifications::{ImapNotificationRepository, ImapNotificationService},
    },
    outbound::mailbox_pg::PgMailboxSync,
};
use imap_engine::domain::{
    models::{Error, Notification},
    ports::Notifier,
};

/// The engine keeps a notification pending until this acknowledges it.
pub struct InProcessImapNotifier<Repository = PgMailboxSync>(
    pub ImapNotificationService<Repository>,
);

impl InProcessImapNotifier {
    /// Commit through the email service's IMAP mailbox state.
    pub fn new(db: sqlx::PgPool) -> Self {
        Self(ImapNotificationService(PgMailboxSync::new(
            db,
            email::domain::models::UserProvider::Imap,
        )))
    }
}

// The engine holds its notifier as `Arc<dyn Notifier>`.
#[async_trait::async_trait]
impl<Repository: ImapNotificationRepository> Notifier for InProcessImapNotifier<Repository> {
    async fn notify(&self, notification: Notification) -> Result<(), Error> {
        match self.0.receive(notification).await {
            // A superseded binding has nothing left to wake; acknowledge it.
            Ok(()) | Err(MailboxError::Stale) => Ok(()),
            Err(error) => {
                tracing::warn!(%error, "IMAP notification could not be persisted");
                Err(Error::ConnectionUnavailable)
            }
        }
    }
}

#[cfg(test)]
mod test;
