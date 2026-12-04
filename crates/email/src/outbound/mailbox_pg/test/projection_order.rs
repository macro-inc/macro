//! Which queued projection event a claim takes: everything that is not an
//! import's message first, then import messages, each in the order they came
//! due.

use super::fixture;
use crate::domain::mailbox::projection::MailboxProjectionRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use uuid::Uuid;

/// Queues a projection event with `payload`, due `due_seconds_ago`.
async fn queue(db: &PgPool, link: Uuid, payload: serde_json::Value, due_seconds_ago: f64) -> Uuid {
    let id = macro_uuid::generate_uuid_v7();
    sqlx::query!(
        "INSERT INTO email_projection_outbox (id,link_id,generation,payload,available_at) VALUES ($1,$2,1,$3,now() - make_interval(secs => $4))",
        id,
        link,
        payload,
        due_seconds_ago
    )
    .execute(db)
    .await
    .unwrap();
    id
}

fn message(is_import: bool) -> serde_json::Value {
    serde_json::json!({
        "kind": "message",
        "message_id": Uuid::from_u128(1),
        "thread_id": Uuid::from_u128(2),
        "provider_id": "message",
        "is_import": is_import,
        "is_new": true,
        "was_draft": false,
        "is_draft": false,
        "is_sent": false,
        "calendar_parts": [],
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn new_mail_is_projected_ahead_of_an_imports_queued_messages(db: PgPool) {
    let (repo, link) = fixture(&db).await;
    let first_import = queue(&db, link, message(true), 120.0).await;
    let second_import = queue(&db, link, message(true), 60.0).await;
    let new_mail = queue(&db, link, message(false), 1.0).await;
    let link_changed = queue(&db, link, serde_json::json!({"kind": "link_changed"}), 30.0).await;

    let mut order = Vec::new();
    while let Some(lease) = repo
        .claim_projection(macro_uuid::generate_uuid_v7())
        .await
        .unwrap()
    {
        order.push(lease.id);
    }

    assert_eq!(order, [link_changed, new_mail, first_import, second_import]);
}
