//! Outlook keeps a message's ETag when only its read state changes, so a read
//! of the same version can still carry organization Macro hasn't stored.

use super::*;
use email_api_client_core::models::{Attention, MailboxMessage, MailboxState};

struct Mailbox {
    sync: PgMailboxSync,
    db: PgPool,
    link: Uuid,
    lease: MessageLease,
}

struct Stored {
    is_read: bool,
    is_starred: bool,
    thread_read: bool,
    inbox_visible: bool,
    folder: Option<String>,
    state: serde_json::Value,
    categories: Vec<String>,
}

impl Mailbox {
    async fn new(db: PgPool) -> Self {
        let (sync, link) = fixture(&db).await;
        let stream = sync
            .claim_stream(macro_uuid::generate_uuid_v7(), StreamClaim::LongestDue)
            .await
            .unwrap()
            .into_lease()
            .unwrap();
        sync.commit_page(&stream, &page(), POLL_SCHEDULE)
            .await
            .unwrap();
        let mut lease = sync
            .claim_message(macro_uuid::generate_uuid_v7())
            .await
            .unwrap()
            .into_lease()
            .unwrap();
        lease.is_import = false;
        Self {
            sync,
            db,
            link,
            lease,
        }
    }

    fn unread_in_inbox(&self) -> MailboxMessage {
        let state = MailboxState {
            in_inbox: true,
            attention: Attention::Primary,
            ..Default::default()
        };
        snapshot(self.link, self.lease.provider_id.as_str(), state, "v1")
    }

    async fn read(&self, message: MailboxMessage) {
        self.sync.ingest(&self.lease, message).await.unwrap();
    }

    /// Delivers the message's projection events queued so far and says how
    /// many there were.
    async fn project(&self) -> usize {
        drop_catalog_announcements(&self.db, self.link).await;
        sqlx::query_scalar!(
            "DELETE FROM email_projection_outbox WHERE link_id = $1 RETURNING id",
            self.link
        )
        .fetch_all(&self.db)
        .await
        .unwrap()
        .len()
    }

    async fn stored(&self) -> Stored {
        let row = sqlx::query!(
            r#"
            SELECT m.is_read,m.is_starred,t.is_read AS thread_read,t.inbox_visible,
                m.provider_folder_id,m.mailbox_state AS "state!",
                ARRAY(SELECT l.provider_label_id FROM email_message_labels ml JOIN email_labels l ON l.id = ml.label_id
                    WHERE ml.message_id = m.id ORDER BY 1) AS "categories!"
            FROM email_messages m JOIN email_threads t ON t.id = m.thread_id
            WHERE m.link_id = $1 AND m.provider_id = $2
        "#,
            self.link,
            self.lease.provider_id.as_str()
        )
        .fetch_one(&self.db)
        .await
        .unwrap();
        Stored {
            is_read: row.is_read,
            is_starred: row.is_starred,
            thread_read: row.thread_read,
            inbox_visible: row.inbox_visible,
            folder: row.provider_folder_id,
            state: row.state,
            categories: row.categories,
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_message_read_in_outlook_turns_read_though_its_version_is_unchanged(db: PgPool) {
    let mailbox = Mailbox::new(db).await;
    mailbox.read(mailbox.unread_in_inbox()).await;
    assert_eq!(mailbox.project().await, 1);
    assert!(!mailbox.stored().await.thread_read);

    let mut read = mailbox.unread_in_inbox();
    read.state.is_read = true;
    read.content.message.is_read = true;
    mailbox.read(read.clone()).await;

    let stored = mailbox.stored().await;
    assert!(stored.is_read);
    assert!(stored.thread_read);
    assert_eq!(stored.state["is_read"], true);
    assert_eq!(
        mailbox.project().await,
        1,
        "the change is projected so open lists refresh"
    );
    mailbox.read(read).await;
    assert_eq!(
        mailbox.project().await,
        0,
        "reading the change again writes nothing"
    );

    let mut unread = mailbox.unread_in_inbox();
    unread.state.is_read = false;
    mailbox.read(unread).await;
    let stored = mailbox.stored().await;
    assert!(!stored.is_read, "marking it unread again comes back too");
    assert!(!stored.thread_read);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_change_is_projected_while_its_version_is_still_projecting(db: PgPool) {
    let mailbox = Mailbox::new(db).await;
    mailbox.read(mailbox.unread_in_inbox()).await;
    let mut read = mailbox.unread_in_inbox();
    read.state.is_read = true;
    read.content.message.is_read = true;
    mailbox.read(read).await;

    assert_eq!(
        mailbox.project().await,
        2,
        "the arrival's event may have read the message before the change"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_flag_folder_or_category_change_applies_though_the_version_is_unchanged(db: PgPool) {
    let mailbox = Mailbox::new(db).await;
    mailbox.read(mailbox.unread_in_inbox()).await;

    let mut flagged = mailbox.unread_in_inbox();
    flagged.state.is_flagged = true;
    flagged.content.message.is_starred = true;
    mailbox.read(flagged.clone()).await;
    assert!(mailbox.stored().await.is_starred);

    let mut archived = flagged;
    archived.state.in_inbox = false;
    archived.folder_id = Some(ProviderId::new("archive").unwrap());
    mailbox.read(archived.clone()).await;
    let stored = mailbox.stored().await;
    assert_eq!(stored.folder.as_deref(), Some("archive"));
    assert!(!stored.inbox_visible);

    let mut recategorized = archived;
    recategorized.tags = vec!["Blue".into(), "Green".into()];
    mailbox.read(recategorized).await;
    assert_eq!(mailbox.stored().await.categories, ["Blue", "Green"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_of_the_stored_version_and_organization_writes_nothing(db: PgPool) {
    let mailbox = Mailbox::new(db).await;
    let mut message = mailbox.unread_in_inbox();
    message.tags = vec!["Green".into(), "Blue".into(), "Green".into()];
    mailbox.read(message.clone()).await;
    mailbox.project().await;
    let version = || {
        sqlx::query_scalar!(
            r#"SELECT xmin::text AS "version!" FROM email_messages WHERE link_id = $1"#,
            mailbox.link
        )
        .fetch_one(&mailbox.db)
    };
    let before = version().await.unwrap();

    message.tags.reverse();
    mailbox.read(message).await;

    assert_eq!(version().await.unwrap(), before);
    assert_eq!(mailbox.project().await, 0);
}
