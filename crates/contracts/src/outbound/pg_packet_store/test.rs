use chrono::Duration;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

use super::*;
use crate::domain::lifecycle::fixtures::{CREATED_AT, SARAH, SENT_AT, acme_input, at, draft_of};
use crate::domain::models::{DraftInput, PacketOwner};
use crate::domain::notices::change_owed;
use crate::domain::ports::{MailKind, SigningSecret};

const AVERY: &str = "macro|avery.lee@macro.example";
const OTHER: &str = "macro|someone.else@macro.example";

async fn insert_user(pool: &PgPool, user_id: &str) {
    let email = user_id.trim_start_matches("macro|");
    let macro_user_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)"#,
        macro_user_id,
        email,
        format!("cus_{macro_user_id}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        user_id,
        email,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
}

/// A draft of `user`'s whose two documents are stored and free.
async fn draft_with_documents(store: &PgPacketStore, user: &str) -> Packet {
    let input = acme_input();
    let mut packet = draft_of(DraftInput {
        owner: PacketOwner {
            id: user.to_owned(),
            name: "Avery Lee".to_owned(),
        },
        ..input
    });
    packet.id = PacketId::generate();
    // Each packet gets documents of its own, as two uploads would.
    let mut renamed = Vec::new();
    for document in &mut packet.documents {
        let fresh = DocumentId::generate();
        renamed.push((document.id, fresh));
        document.id = fresh;
        store
            .add_document(
                user,
                &StoredDocument {
                    id: fresh,
                    file_id: format!("file-{}", fresh.0),
                    name: document.name.clone(),
                    page_count: document.page_count,
                    byte_size: 1024,
                    sha256: document.sha256.clone(),
                    source: document.source,
                    converted_from: document.converted_from,
                    packet: None,
                },
            )
            .await
            .unwrap();
    }
    for field in &mut packet.fields {
        let (_, fresh) = renamed
            .iter()
            .find(|(old, _)| *old == field.document_id)
            .unwrap();
        field.document_id = *fresh;
    }
    packet
}

async fn created(store: &PgPacketStore, user: &str) -> Packet {
    let packet = draft_with_documents(store, user).await;
    store
        .create(user, change_owed(None, packet, at(CREATED_AT)))
        .await
        .unwrap()
}

fn send(now: chrono::DateTime<Utc>) -> Decide {
    Box::new(move |current| {
        let sent = crate::domain::lifecycle::send_packet(current, now)?;
        Ok(change_owed(Some(current), sent, now))
    })
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_created_packet_reads_back_and_holds_its_documents(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);

    let packet = created(&store, AVERY).await;

    let owner = Reach::Owner(AVERY.to_owned());
    assert_eq!(
        store.packet(&owner, packet.id).await.unwrap(),
        Some(packet.clone())
    );
    assert_eq!(
        store.packets(AVERY, None, 10).await.unwrap(),
        std::slice::from_ref(&packet)
    );
    for document in &packet.documents {
        let stored = store
            .packet_document(packet.id, document.id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(stored.packet, Some(packet.id));
        assert_eq!(stored.listed(), *document);
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_packet_is_out_of_another_users_reach(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    insert_user(&pool, OTHER).await;
    let store = PgPacketStore::new(pool);
    let packet = created(&store, AVERY).await;
    let other = Reach::Owner(OTHER.to_owned());

    assert_eq!(store.packet(&other, packet.id).await.unwrap(), None);
    assert!(store.packets(OTHER, None, 10).await.unwrap().is_empty());
    assert!(matches!(
        store.change(other, packet.id, send(at(SENT_AT))).await,
        Err(ContractsError::NotFound)
    ));
    assert!(matches!(
        store.delete(OTHER, packet.id, Box::new(|_| Ok(()))).await,
        Err(ContractsError::NotFound)
    ));
    let ids: Vec<DocumentId> = packet.documents.iter().map(|each| each.id).collect();
    assert!(store.documents(OTHER, &ids).await.unwrap().is_empty());
    assert!(
        store
            .packet(&Reach::Any, packet.id)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_packet_cannot_take_a_document_that_is_not_free_and_its_owners(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    insert_user(&pool, OTHER).await;
    let store = PgPacketStore::new(pool);
    let first = created(&store, AVERY).await;

    // A second packet listing a document the first one holds.
    let mut second = draft_with_documents(&store, AVERY).await;
    second.documents[0].id = first.documents[0].id;
    second.fields.clear();
    assert!(matches!(
        store
            .create(AVERY, change_owed(None, second.clone(), at(CREATED_AT)))
            .await,
        Err(ContractsError::NotFound)
    ));
    // The refused packet left nothing behind.
    let owner = Reach::Owner(AVERY.to_owned());
    assert_eq!(store.packet(&owner, second.id).await.unwrap(), None);

    // Someone else's packet listing one of Avery's free documents.
    let free = draft_with_documents(&store, AVERY).await;
    let mut theirs = draft_with_documents(&store, OTHER).await;
    theirs.documents[0].id = free.documents[0].id;
    theirs.fields.clear();
    assert!(matches!(
        store
            .create(OTHER, change_owed(None, theirs, at(CREATED_AT)))
            .await,
        Err(ContractsError::NotFound)
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_change_stores_the_packet_its_secrets_and_its_mail_together(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let draft = created(&store, AVERY).await;
    let owner = Reach::Owner(AVERY.to_owned());

    let sent = store
        .change(owner.clone(), draft.id, send(at(SENT_AT)))
        .await
        .unwrap();

    assert_eq!(
        store.packet(&owner, draft.id).await.unwrap(),
        Some(sent.clone())
    );
    assert_eq!(
        store
            .due_packets(at(SENT_AT) + Duration::days(4), 10)
            .await
            .unwrap(),
        [draft.id]
    );
    assert!(store.due_packets(at(SENT_AT), 10).await.unwrap().is_empty());

    let mail = store.claim_mail(10).await.unwrap();
    assert_eq!(mail.len(), 1);
    assert_eq!(mail[0].packet, draft.id);
    assert_eq!(mail[0].message.kind, MailKind::Invitation);
    assert_eq!(mail[0].attempts, 1);
    let secret = mail[0].message.link.clone().unwrap();
    let access = sent.recipient(SARAH).unwrap().access.clone().unwrap();
    assert_eq!(
        store.token(secret.hash()).await.unwrap(),
        Some(StoredToken {
            packet: draft.id,
            recipient: SARAH,
            grant: TokenGrant::Sign {
                access: access.token_id
            },
        })
    );
    assert_eq!(
        store.token(SigningSecret::generate().hash()).await.unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_change_stores_nothing(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let draft = created(&store, AVERY).await;
    let owner = Reach::Owner(AVERY.to_owned());

    let refused = store
        .change(
            owner.clone(),
            draft.id,
            Box::new(|_| Err(crate::domain::models::PacketError::CannotSend.into())),
        )
        .await;

    assert!(matches!(refused, Err(ContractsError::Packet(_))));
    assert_eq!(store.packet(&owner, draft.id).await.unwrap(), Some(draft));
    assert!(store.claim_mail(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn claimed_mail_waits_for_its_next_try_and_is_gone_once_finished(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool.clone());
    let draft = created(&store, AVERY).await;
    store
        .change(Reach::Owner(AVERY.to_owned()), draft.id, send(at(SENT_AT)))
        .await
        .unwrap();

    let first = store.claim_mail(10).await.unwrap();
    // A second worker, or a second round, does not send the same message.
    assert!(store.claim_mail(10).await.unwrap().is_empty());

    // Once its wait is over it is offered again, with the attempt counted.
    sqlx::query!("UPDATE contract_outbox SET next_attempt_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let second = store.claim_mail(10).await.unwrap();
    assert_eq!(second[0].id, first[0].id);
    assert_eq!(second[0].attempts, 2);

    store.finish_mail(first[0].id).await.unwrap();
    sqlx::query!("UPDATE contract_outbox SET next_attempt_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(store.claim_mail(10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merge_moves_documents_and_removes_the_source_with_what_it_owed(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let target = created(&store, AVERY).await;
    let source = created(&store, AVERY).await;
    let owner = Reach::Owner(AVERY.to_owned());
    store
        .change(owner.clone(), source.id, send(at(SENT_AT)))
        .await
        .unwrap();
    let secret = store.claim_mail(10).await.unwrap()[0]
        .message
        .link
        .clone()
        .unwrap();
    assert!(store.token(secret.hash()).await.unwrap().is_some());

    let now = at(SENT_AT) + Duration::hours(1);
    let merged = store
        .merge(
            AVERY,
            target.id,
            source.id,
            Box::new(move |into, from| {
                let merged = crate::domain::lifecycle::merge_packets(into, from, now)?;
                Ok(change_owed(Some(into), merged, now))
            }),
        )
        .await
        .unwrap();

    assert_eq!(store.packet(&owner, source.id).await.unwrap(), None);
    assert_eq!(store.token(secret.hash()).await.unwrap(), None);
    assert_eq!(
        store.packets(AVERY, None, 10).await.unwrap(),
        std::slice::from_ref(&merged)
    );
    // The target keeps its documents. The source's copies of the same bytes
    // were not taken, so they are free for the worker to delete.
    let source_ids: Vec<DocumentId> = source.documents.iter().map(|each| each.id).collect();
    let left = store.documents(AVERY, &source_ids).await.unwrap();
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|document| document.packet.is_none()));
    for document in &merged.documents {
        assert!(
            store
                .packet_document(merged.id, document.id)
                .await
                .unwrap()
                .is_some()
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_merge_needs_both_packets_to_be_the_callers(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    insert_user(&pool, OTHER).await;
    let store = PgPacketStore::new(pool);
    let mine = created(&store, AVERY).await;
    let theirs = created(&store, OTHER).await;

    let refused = store
        .merge(
            AVERY,
            mine.id,
            theirs.id,
            Box::new(|into, _| Ok(change_owed(Some(into), into.clone(), at(SENT_AT)))),
        )
        .await;

    assert!(matches!(refused, Err(ContractsError::NotFound)));
    assert!(
        store
            .packet(&Reach::Any, theirs.id)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_a_packet_frees_its_documents_for_cleanup(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let packet = created(&store, AVERY).await;

    let kept = store
        .delete(
            AVERY,
            packet.id,
            Box::new(|_| Err(crate::domain::models::PacketError::NotDraft.into())),
        )
        .await;
    assert!(matches!(kept, Err(ContractsError::Packet(_))));
    assert!(
        store
            .packet(&Reach::Any, packet.id)
            .await
            .unwrap()
            .is_some()
    );

    store
        .delete(AVERY, packet.id, Box::new(|_| Ok(())))
        .await
        .unwrap();

    assert_eq!(store.packet(&Reach::Any, packet.id).await.unwrap(), None);
    // Documents imported a moment ago are left alone; old ones go.
    let recent = chrono::Utc::now() - Duration::hours(1);
    assert!(
        store
            .forget_unattached(recent, 10)
            .await
            .unwrap()
            .is_empty()
    );
    let later = chrono::Utc::now() + Duration::hours(1);
    let mut files = store.forget_unattached(later, 10).await.unwrap();
    files.sort();
    let mut expected: Vec<String> = packet
        .documents
        .iter()
        .map(|document| format!("file-{}", document.id.0))
        .collect();
    expected.sort();
    assert_eq!(files, expected);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_free_document_of_the_callers_can_be_forgotten(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    insert_user(&pool, OTHER).await;
    let store = PgPacketStore::new(pool);
    let held = created(&store, AVERY).await;
    let free = draft_with_documents(&store, AVERY).await;
    let free_id = free.documents[0].id;

    assert_eq!(
        store
            .forget_document(AVERY, held.documents[0].id)
            .await
            .unwrap(),
        None
    );
    assert_eq!(store.forget_document(OTHER, free_id).await.unwrap(), None);
    assert_eq!(
        store.forget_document(AVERY, free_id).await.unwrap(),
        Some(format!("file-{}", free_id.0))
    );
    assert!(store.documents(AVERY, &[free_id]).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn packets_page_newest_first(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let oldest = created(&store, AVERY).await;
    let middle = created(&store, AVERY).await;
    let newest = created(&store, AVERY).await;

    let first = store.packets(AVERY, None, 2).await.unwrap();
    let second = store.packets(AVERY, Some(middle.id), 2).await.unwrap();

    let ids = |page: &[Packet]| page.iter().map(|packet| packet.id).collect::<Vec<_>>();
    assert_eq!(ids(&first), [newest.id, middle.id]);
    assert_eq!(ids(&second), [oldest.id]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn starter_databases_are_seeded_once_and_the_limit_holds(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let starter = |name: &str, color| ContractDatabase {
        id: DatabaseId(Uuid::now_v7()),
        name: name.to_owned(),
        color,
    };
    let starters = [
        starter("Customer Agreements", DatabaseColor::Green),
        starter("NDAs", DatabaseColor::Amber),
    ];

    let seeded = store.seed_databases(AVERY, &starters).await.unwrap();
    // A second first visit, with ids of its own, adds nothing.
    let again = store
        .seed_databases(
            AVERY,
            &[starter("Customer Agreements", DatabaseColor::Green)],
        )
        .await
        .unwrap();

    assert_eq!(seeded, starters);
    assert_eq!(again, starters);

    let third = starter("Offer Letters", DatabaseColor::Cyan);
    assert!(store.add_database(AVERY, &third, 3).await.unwrap());
    let fourth = starter("Vendor MSAs", DatabaseColor::Violet);
    assert!(!store.add_database(AVERY, &fourth, 3).await.unwrap());
    assert_eq!(store.databases(AVERY).await.unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_an_account_removes_its_packets_and_frees_its_documents(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool.clone());
    let packet = created(&store, AVERY).await;
    store
        .change(Reach::Owner(AVERY.to_owned()), packet.id, send(at(SENT_AT)))
        .await
        .unwrap();

    sqlx::query!(r#"DELETE FROM "User" WHERE id = $1"#, AVERY)
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(store.packet(&Reach::Any, packet.id).await.unwrap(), None);
    assert!(store.claim_mail(10).await.unwrap().is_empty());
    // The document rows outlive the account so the worker can delete their files.
    let later = chrono::Utc::now() + Duration::hours(1);
    assert_eq!(store.forget_unattached(later, 10).await.unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn changed_packets_are_the_callers_and_newer_than_the_mark(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    insert_user(&pool, OTHER).await;
    let store = PgPacketStore::new(pool.clone());
    let old = created(&store, AVERY).await;
    let theirs = created(&store, OTHER).await;
    sqlx::query!("UPDATE contract_packet_entities SET updated_at = now() - interval '1 hour'")
        .execute(&pool)
        .await
        .unwrap();
    let mark = chrono::Utc::now() - Duration::minutes(30);
    let fresh = created(&store, AVERY).await;
    let touched = store
        .change(Reach::Owner(AVERY.to_owned()), old.id, send(at(SENT_AT)))
        .await
        .unwrap();

    let changed = store.changed_packets(AVERY, mark, 10).await.unwrap();

    let packets: Vec<Packet> = changed.into_iter().map(|(packet, _)| packet).collect();
    assert_eq!(packets, [fresh, touched]);
    assert!(
        store
            .changed_packets(OTHER, mark, 10)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .packet(&Reach::Any, theirs.id)
            .await
            .unwrap()
            .is_some()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_packet_the_worker_failed_on_is_put_off_but_never_brought_forward(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool);
    let draft = created(&store, AVERY).await;
    store
        .change(Reach::Owner(AVERY.to_owned()), draft.id, send(at(SENT_AT)))
        .await
        .unwrap();
    let due = at(SENT_AT) + Duration::days(3);
    assert_eq!(store.due_packets(due, 10).await.unwrap(), [draft.id]);

    store
        .put_off(draft.id, due + Duration::hours(1))
        .await
        .unwrap();
    assert!(store.due_packets(due, 10).await.unwrap().is_empty());
    assert_eq!(
        store
            .due_packets(due + Duration::hours(1), 10)
            .await
            .unwrap(),
        [draft.id]
    );

    // Putting it off to an earlier time leaves the later one in place.
    store.put_off(draft.id, due).await.unwrap();
    assert!(store.due_packets(due, 10).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_that_does_not_decode_is_dropped_and_old_mail_can_still_be_claimed(pool: PgPool) {
    insert_user(&pool, AVERY).await;
    let store = PgPacketStore::new(pool.clone());
    let draft = created(&store, AVERY).await;
    store
        .change(Reach::Owner(AVERY.to_owned()), draft.id, send(at(SENT_AT)))
        .await
        .unwrap();
    // One unreadable row, and the readable one after far more tries than
    // the worker ever makes.
    sqlx::query!(
        r#"INSERT INTO contract_outbox (id, packet_id, message) VALUES ($1, $2, '{"kind":"nonsense"}')"#,
        Uuid::now_v7(),
        draft.id.0
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!("UPDATE contract_outbox SET attempts = 500 WHERE message->>'kind' = 'invitation'")
        .execute(&pool)
        .await
        .unwrap();

    let claimed = store.claim_mail(10).await.unwrap();

    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].message.kind, MailKind::Invitation);
    let left = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM contract_outbox"#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 1);
}
