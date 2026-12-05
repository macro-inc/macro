//! Delivers the in-process engine's durable wakeups to the email domain.
use email_core::mailbox::MailboxError;
use email_core::mailbox::imap_notifications::ImapNotificationRepository;
use email_core::mailbox::imap_notifications::ImapNotificationService;
use email_outbound::mailbox_pg::PgMailboxSync;
use imap_engine_core::{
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
            email_core::models::UserProvider::Imap,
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
