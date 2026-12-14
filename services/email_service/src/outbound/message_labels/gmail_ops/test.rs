use super::*;
use email_links_core::ports::LinkReads;
use email_types::gmail::gmail_ops::ModifyMessageLabelsPayload;
use email_types::gmail::gmail_ops::{GmailMessageRef, ModifyMessageLabelsBatchPayload};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::io::Write;
use std::sync::{Arc, Mutex};
use tracing::instrument::WithSubscriber;

const THREAD: Uuid = Uuid::from_u128(0xb1);
const ARCHIVE: Uuid = Uuid::from_u128(0xf1);
const UNARCHIVE: Uuid = Uuid::from_u128(0xf2);

#[derive(Clone, Default)]
struct EventOutput(Arc<Mutex<Vec<u8>>>);

impl Write for EventOutput {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn retryable_listener_emits_one_debug_event_with_error_and_payload_in_its_handler_span() {
    use email_types::gmail::gmail_ops::GmailOpsOperation;
    use email_types::service::pubsub::{DetailedError, FailureReason};

    let data = GmailOpsPubsubMessage {
        link_id: Uuid::from_u128(0xa1),
        operation: GmailOpsOperation::ModifyMessageLabels(ModifyMessageLabelsPayload {
            db_message_id: Uuid::from_u128(0xb1),
            provider_message_id: "message-1".into(),
            labels_to_add: vec!["Label_work".into()],
            labels_to_remove: vec!["INBOX".into()],
            pending_write_id: Some(ARCHIVE),
        }),
    };
    let error = DetailedError {
        reason: FailureReason::DatabaseQueryFailed,
        source: anyhow::anyhow!("database unavailable")
            .context("Failed to fetch link from database"),
    };
    let output = EventOutput::default();
    let writer = output.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::DEBUG)
        .without_time()
        .with_ansi(false)
        .with_target(false)
        .with_writer(move || writer.clone())
        .finish();

    crate::pubsub::gmail_ops::error_handlers::handle_retryable_error(&data, &error)
        .with_subscriber(subscriber)
        .await
        .expect("retryable delivery remains unacknowledged");

    assert_eq!(
        String::from_utf8(output.0.lock().unwrap().clone()).unwrap(),
        format!(
            "DEBUG handle_retryable_error: Retryable error processing gmail ops message. error={error:?} payload={:?}\n",
            data.operation
        )
    );
}

async fn messages_with_label(pool: &PgPool, provider_label_id: &str) -> Vec<Uuid> {
    sqlx::query_scalar!(
        r#"
        SELECT ml.message_id FROM email_message_labels ml
        JOIN email_labels l ON l.id = ml.label_id
        WHERE l.provider_label_id = $1
        ORDER BY ml.message_id
        "#,
        provider_label_id
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn pending_markers(pool: &PgPool) -> Vec<(Uuid, Uuid)> {
    sqlx::query!(
        "SELECT message_id, write_id FROM email_gmail_pending_label_writes ORDER BY message_id, seq"
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|marker| (marker.message_id, marker.write_id))
    .collect()
}

async fn thread_state(pool: &PgPool) -> (bool, bool) {
    let thread = sqlx::query!(
        "SELECT inbox_visible, is_read FROM email_threads WHERE id = $1",
        THREAD
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (thread.inbox_visible, thread.is_read)
}

async fn link(pool: &PgPool) -> Link {
    email_links_outbound::PgEmailLinks::new(pool.clone())
        .link_by_id(Uuid::from_u128(0xa1))
        .await
        .unwrap()
        .unwrap()
}

fn message(id: u128) -> GmailMessageRef {
    GmailMessageRef {
        db_message_id: Uuid::from_u128(id),
        provider_message_id: format!("msg-{}", char::from_digit(id as u32, 16).unwrap()),
    }
}

fn inbox_write(
    write_id: Uuid,
    present: bool,
    messages: Vec<GmailMessageRef>,
) -> ModifyMessageLabelsBatchPayload {
    let label = vec!["INBOX".to_string()];
    ModifyMessageLabelsBatchPayload {
        messages,
        labels_to_add: if present { label.clone() } else { vec![] },
        labels_to_remove: if present { vec![] } else { label },
        pending_write_id: Some(write_id),
    }
}

/// A newer write unarchives message B locally, as staging does.
async fn unarchive_b(pool: &PgPool) {
    let mut tx = pool.begin().await.unwrap();
    sqlx::query!(
        "INSERT INTO email_message_labels (message_id, label_id) VALUES ($1, $2)",
        Uuid::from_u128(0xb),
        Uuid::from_u128(0xc1),
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    email_labels_core::state::mark_pending_label_writes(
        &mut email_labels_outbound::PgLabelState(&mut tx),
        Uuid::from_u128(0xa1),
        &[Uuid::from_u128(0xb)],
        "INBOX",
        true,
        UNARCHIVE,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

fn message_ids(payload: &ModifyMessageLabelsBatchPayload) -> Vec<Uuid> {
    payload
        .messages
        .iter()
        .map(|message| message.db_message_id)
        .collect()
}

/// Stages `write_id` on `provider_label_id` of each message, after every
/// write already staged.
async fn stage(pool: &PgPool, messages: &[u128], provider_label_id: &str, write_id: Uuid) {
    let ids: Vec<Uuid> = messages.iter().copied().map(Uuid::from_u128).collect();
    email_labels_core::state::mark_pending_label_writes(
        &mut email_labels_outbound::PgLabelCatalog(&pool),
        Uuid::from_u128(0xa1),
        &ids,
        provider_label_id,
        true,
        write_id,
    )
    .await
    .unwrap();
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn newer_writes_count_the_messages_with_a_live_later_write_on_each_label(pool: PgPool) {
    let trash = Uuid::from_u128(0xf3);
    let expired = Uuid::from_u128(0xf4);
    let spam = Uuid::from_u128(0xf5);
    let unread = Uuid::from_u128(0xf6);
    stage(&pool, &[0xa, 0xb], "TRASH", trash).await;
    stage(&pool, &[0xc], "TRASH", expired).await;
    sqlx::query!(
        "UPDATE email_gmail_pending_label_writes SET expires_at = now() - interval '1 minute' WHERE write_id = $1",
        expired
    )
    .execute(&pool)
    .await
    .unwrap();
    stage(&pool, &[0xb], "SPAM", spam).await;
    stage(&pool, &[0xa], "UNREAD", unread).await;
    let gmail_ops = PgGmailOps(pool.clone());
    let folders = ["TRASH".to_string(), "SPAM".to_string()];

    let archive = ids(&[0xa, 0xb, 0xc]);
    assert_eq!(
        gmail_ops
            .newer_writes(&archive, &folders, ARCHIVE)
            .await
            .unwrap(),
        [
            NewerLabelWrites {
                provider_label_id: "SPAM".into(),
                messages: 1,
            },
            NewerLabelWrites {
                provider_label_id: "TRASH".into(),
                messages: 2,
            },
        ]
    );
    assert_eq!(
        gmail_ops
            .newer_writes(&ids(&[0xc]), &folders, ARCHIVE)
            .await
            .unwrap(),
        [],
        "an expired write is not counted"
    );
    assert_eq!(
        gmail_ops
            .newer_writes(&ids(&[0xa, 0xb]), &["INBOX".to_string()], trash)
            .await
            .unwrap(),
        [],
        "the archive was staged before the Trash"
    );
    assert_eq!(
        gmail_ops
            .newer_writes(&archive, &folders, Uuid::from_u128(0xff))
            .await
            .unwrap(),
        [],
        "a write with no rows has nothing newer"
    );
}

fn ids(values: &[u128]) -> Vec<Uuid> {
    values.iter().copied().map(Uuid::from_u128).collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn an_older_write_waits_for_a_newer_one_and_sends_once_gmail_rejects_it(pool: PgPool) {
    unarchive_b(&pool).await;
    let archive = inbox_write(
        ARCHIVE,
        false,
        vec![message(0xa), message(0xb), message(0xc)],
    );
    let turns = label_write_turns(&pool, &archive, &message_ids(&archive), ARCHIVE)
        .await
        .unwrap();
    assert_eq!(turns[&Uuid::from_u128(0xa)], LabelWriteTurn::Send);
    assert_eq!(turns[&Uuid::from_u128(0xb)], LabelWriteTurn::Wait);

    revert_db_changes(
        &pool,
        &link(&pool).await,
        &inbox_write(UNARCHIVE, true, vec![message(0xb)]),
        vec![Uuid::from_u128(0xb)],
    )
    .await
    .unwrap();

    // B is archived again, and the archive now sends it with the others.
    assert!(messages_with_label(&pool, "INBOX").await.is_empty());
    let turns = label_write_turns(&pool, &archive, &message_ids(&archive), ARCHIVE)
        .await
        .unwrap();
    assert!(turns.values().all(|turn| *turn == LabelWriteTurn::Send));
    assert_eq!(thread_state(&pool).await, (false, true));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn a_confirmed_newer_write_supersedes_the_older_one(pool: PgPool) {
    unarchive_b(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    email_labels_core::state::confirm_pending_label_writes(
        &mut email_labels_outbound::PgLabelState(&mut tx),
        &[Uuid::from_u128(0xb)],
        UNARCHIVE,
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let archive = inbox_write(ARCHIVE, false, vec![message(0xa), message(0xb)]);
    let turns = label_write_turns(&pool, &archive, &message_ids(&archive), ARCHIVE)
        .await
        .unwrap();
    assert_eq!(turns[&Uuid::from_u128(0xa)], LabelWriteTurn::Send);
    assert_eq!(turns[&Uuid::from_u128(0xb)], LabelWriteTurn::Superseded);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn rejected_batch_reverts_only_the_messages_its_write_was_newest_on(pool: PgPool) {
    unarchive_b(&pool).await;

    revert_db_changes(
        &pool,
        &link(&pool).await,
        &inbox_write(ARCHIVE, false, vec![message(0xa), message(0xb)]),
        vec![Uuid::from_u128(0xa), Uuid::from_u128(0xb)],
    )
    .await
    .unwrap();

    // B keeps the newer unarchive; C was not in this batch.
    assert_eq!(
        messages_with_label(&pool, "INBOX").await,
        vec![Uuid::from_u128(0xa), Uuid::from_u128(0xb)]
    );
    assert_eq!(
        pending_markers(&pool).await,
        vec![
            (Uuid::from_u128(0xb), UNARCHIVE),
            (Uuid::from_u128(0xc), ARCHIVE),
        ]
    );
    assert_eq!(thread_state(&pool).await, (true, true));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn rejected_mark_read_restores_the_unread_message_and_thread(pool: PgPool) {
    let mark_read = Uuid::from_u128(0xf3);
    sqlx::query!(
        r#"
        INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
        VALUES ($1, $2, 'UNREAD', 'UNREAD', 'Show', 'LabelShow', 'System', NOW())
        "#,
        Uuid::from_u128(0xc2),
        Uuid::from_u128(0xa1),
    )
    .execute(&pool)
    .await
    .unwrap();
    email_labels_core::state::mark_pending_label_writes(
        &mut email_labels_outbound::PgLabelCatalog(&pool),
        Uuid::from_u128(0xa1),
        &[Uuid::from_u128(0xa)],
        "UNREAD",
        false,
        mark_read,
    )
    .await
    .unwrap();
    let batch = ModifyMessageLabelsBatchPayload {
        messages: vec![message(0xa)],
        labels_to_add: vec![],
        labels_to_remove: vec!["UNREAD".to_string()],
        pending_write_id: Some(mark_read),
    };

    revert_db_changes(
        &pool,
        &link(&pool).await,
        &batch,
        vec![Uuid::from_u128(0xa)],
    )
    .await
    .unwrap();

    assert_eq!(
        messages_with_label(&pool, "UNREAD").await,
        vec![Uuid::from_u128(0xa)]
    );
    let is_read = sqlx::query_scalar!(
        "SELECT is_read FROM email_messages WHERE id = $1",
        Uuid::from_u128(0xa)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(!is_read);
    assert_eq!(thread_state(&pool).await, (false, false));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("gmail_ops_label_revert"))
)]
async fn rejected_single_message_operation_reverts_its_message(pool: PgPool) {
    let batch = ModifyMessageLabelsBatchPayload::from(ModifyMessageLabelsPayload {
        db_message_id: Uuid::from_u128(0xc),
        provider_message_id: "msg-c".to_string(),
        labels_to_add: vec![],
        labels_to_remove: vec!["INBOX".to_string()],
        pending_write_id: Some(ARCHIVE),
    });

    revert_db_changes(
        &pool,
        &link(&pool).await,
        &batch,
        vec![Uuid::from_u128(0xc)],
    )
    .await
    .unwrap();

    assert_eq!(
        messages_with_label(&pool, "INBOX").await,
        vec![Uuid::from_u128(0xc)]
    );
    assert_eq!(
        pending_markers(&pool).await,
        vec![
            (Uuid::from_u128(0xa), ARCHIVE),
            (Uuid::from_u128(0xb), ARCHIVE),
        ]
    );
}

async fn label_write_turns(
    pool: &PgPool,
    payload: &ModifyMessageLabelsBatchPayload,
    messages: &[Uuid],
    write: Uuid,
) -> Result<HashMap<Uuid, LabelWriteTurn>, InboxPersistenceError> {
    let labels: Vec<_> = payload
        .labels_to_add
        .iter()
        .chain(&payload.labels_to_remove)
        .cloned()
        .collect();
    PgGmailOps(pool.clone())
        .turns(messages, &labels, write)
        .await
}

async fn revert_db_changes(
    pool: &PgPool,
    link: &Link,
    payload: &ModifyMessageLabelsBatchPayload,
    messages: Vec<Uuid>,
) -> Result<(), InboxPersistenceError> {
    PgGmailOps(pool.clone())
        .revert(
            link.id,
            messages,
            LabelWriteRevert::Pending(payload.pending_write_id.expect("marked fixture")),
        )
        .await
        .map(|_| ())
}
