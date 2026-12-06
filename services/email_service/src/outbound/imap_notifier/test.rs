use super::*;
use email::domain::mailbox::MailboxKey;
use imap_engine::domain::models::Binding;
use std::sync::Mutex;

struct Recorded(
    Mutex<Vec<(MailboxKey, Option<i64>)>>,
    fn() -> Result<(), MailboxError>,
);
impl ImapNotificationRepository for Recorded {
    async fn commit(
        &self,
        mailbox: MailboxKey,
        _: bool,
        revision: Option<i64>,
        _: Option<models_email::service::link::MailboxIssue>,
        _: u32,
    ) -> Result<(), MailboxError> {
        self.0.lock().unwrap().push((mailbox, revision));
        (self.1)()
    }
}

fn notification(revision: i64) -> Notification {
    Notification {
        binding: Binding {
            link_id: uuid::Uuid::now_v7(),
            sync_generation: imap_engine::domain::models::SyncGeneration::new(2),
            grant_generation: imap_engine::domain::models::GrantGeneration::new(3),
        },
        credentials_rejected: false,
        revision: Some(revision),
        mailbox_issue: None,
        unreadable_messages: 0,
    }
}

#[tokio::test]
async fn a_committed_or_superseded_notification_is_acknowledged_with_its_revision() {
    let notifier =
        InProcessImapNotifier(ImapNotificationService(Recorded(Mutex::default(), || {
            Ok(())
        })));
    let sent = notification(7);
    notifier.notify(sent.clone()).await.unwrap();
    let committed = notifier.0.0.0.lock().unwrap().clone();
    assert_eq!(committed.len(), 1);
    assert_eq!(committed[0].0.link_id, sent.binding.link_id);
    assert_eq!(committed[0].0.sync_generation, 2);
    assert_eq!(committed[0].1, Some(7));

    let stale = InProcessImapNotifier(ImapNotificationService(Recorded(Mutex::default(), || {
        Err(MailboxError::Stale)
    })));
    assert_eq!(stale.notify(notification(8)).await, Ok(()));
}

#[tokio::test]
async fn a_persistence_failure_leaves_the_notification_pending() {
    let notifier =
        InProcessImapNotifier(ImapNotificationService(Recorded(Mutex::default(), || {
            Err(MailboxError::Persistence)
        })));
    assert_eq!(
        notifier.notify(notification(1)).await,
        Err(Error::ConnectionUnavailable)
    );
}
