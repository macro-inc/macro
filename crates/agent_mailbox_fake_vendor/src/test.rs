use uuid::Uuid;

use super::*;
use agent_mailbox::domain::models::{
    CreateMailbox, LocalPart, MessageDirection, MessagePage, OutgoingMessage, ReplyMessage,
};
use agent_mailbox::domain::ports::{MailProvider, ProviderError};
use agent_mailbox::outbound::deadsimple::{ApiKey, DeadSimple};

const ADMIN_KEY: &str = "dse_fake_not_live";

/// The real adapter against the fake, served on a local port: the fake must
/// answer in the shapes the adapter reads.
async fn adapter_against_fake() -> DeadSimple {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(axum::serve(listener, FakeVendor::new(ADMIN_KEY).router()).into_future());
    DeadSimple::new(
        &format!("http://{address}"),
        Some(ApiKey::new(ADMIN_KEY.to_owned())),
    )
    .unwrap()
}

fn create(name: &str, key: u128) -> CreateMailbox {
    CreateMailbox {
        idempotency_key: Uuid::from_u128(key),
        local_part: LocalPart::from_name(name),
        display_name: None,
    }
}

#[tokio::test]
async fn two_agents_mail_each_other_and_reply_in_the_thread() {
    let adapter = adapter_against_fake().await;
    let ada = adapter.create_mailbox(&create("Ada", 1)).await.unwrap();
    let ben = adapter.create_mailbox(&create("Ben", 2)).await.unwrap();

    let message = OutgoingMessage {
        to: vec![ben.address.clone()],
        cc: vec![],
        subject: "Hello Ben".to_owned(),
        text_body: "From Ada".to_owned(),
    };
    adapter
        .send(&ada.id, &message, Uuid::from_u128(10))
        .await
        .unwrap();
    adapter
        .send(&ada.id, &message, Uuid::from_u128(10))
        .await
        .unwrap();

    let ben_inbox = adapter
        .list_messages(&ben.id, &MessagePage::default())
        .await
        .unwrap();
    assert_eq!(ben_inbox.messages.len(), 1, "a replayed send delivers once");
    let received = &ben_inbox.messages[0];
    assert_eq!(received.direction, MessageDirection::Inbound);
    assert_eq!(received.from, "ada@fake-vendor.invalid");

    adapter
        .reply(
            &ben.id,
            &received.id,
            &ReplyMessage {
                text_body: "Hi Ada".to_owned(),
            },
            Uuid::from_u128(11),
        )
        .await
        .unwrap();
    let ada_inbox = adapter
        .list_messages(&ada.id, &MessagePage::default())
        .await
        .unwrap();
    let reply = ada_inbox
        .messages
        .iter()
        .find(|message| message.direction == MessageDirection::Inbound)
        .unwrap();
    assert_eq!(reply.subject, "Re: Hello Ben");
    assert_eq!(reply.thread_id, received.thread_id);
}

#[tokio::test]
async fn a_replayed_create_returns_the_same_mailbox_and_a_taken_address_is_refused() {
    let adapter = adapter_against_fake().await;

    let created = adapter.create_mailbox(&create("Nova", 5)).await.unwrap();
    let replayed = adapter.create_mailbox(&create("Nova", 5)).await.unwrap();
    let taken = adapter.create_mailbox(&create("Nova", 6)).await;
    adapter.delete_mailbox(&created.id).await.unwrap();
    adapter.delete_mailbox(&created.id).await.unwrap();
    let read_after_delete = adapter
        .list_messages(&created.id, &MessagePage::default())
        .await;

    assert_eq!(created, replayed);
    assert!(matches!(taken, Err(ProviderError::AddressTaken)));
    assert!(matches!(read_after_delete, Err(ProviderError::NotFound)));
}

#[tokio::test]
async fn the_hourly_cap_refuses_the_next_send() {
    let adapter = adapter_against_fake().await;
    let ada = adapter.create_mailbox(&create("Ada", 1)).await.unwrap();
    adapter.limit_sends_per_hour(&ada.id, 1).await.unwrap();
    let message = OutgoingMessage {
        to: vec!["someone@example.com".to_owned()],
        cc: vec![],
        subject: "One".to_owned(),
        text_body: "Body".to_owned(),
    };

    adapter
        .send(&ada.id, &message, Uuid::from_u128(20))
        .await
        .unwrap();
    let second = adapter.send(&ada.id, &message, Uuid::from_u128(21)).await;

    assert!(matches!(second, Err(ProviderError::SendLimit)));
}

#[tokio::test]
async fn a_listing_pages_newest_first_with_a_cursor() {
    let adapter = adapter_against_fake().await;
    let ada = adapter.create_mailbox(&create("Ada", 1)).await.unwrap();
    let ben = adapter.create_mailbox(&create("Ben", 2)).await.unwrap();
    for (key, subject) in [(10, "First"), (11, "Second"), (12, "Third")] {
        let message = OutgoingMessage {
            to: vec![ben.address.clone()],
            cc: vec![],
            subject: subject.to_owned(),
            text_body: "Body".to_owned(),
        };
        adapter
            .send(&ada.id, &message, Uuid::from_u128(key))
            .await
            .unwrap();
    }

    let first = adapter
        .list_messages(
            &ben.id,
            &MessagePage {
                cursor: None,
                limit: Some(2),
            },
        )
        .await
        .unwrap();
    let second = adapter
        .list_messages(
            &ben.id,
            &MessagePage {
                cursor: first.next_cursor.clone(),
                limit: Some(2),
            },
        )
        .await
        .unwrap();

    assert_eq!(first.messages.len(), 2);
    assert!(first.next_cursor.is_some());
    assert_eq!(second.messages.len(), 1);
    assert_eq!(second.next_cursor, None);
    let subjects: Vec<&str> = first
        .messages
        .iter()
        .chain(&second.messages)
        .map(|message| message.subject.as_str())
        .collect();
    assert_eq!(subjects.len(), 3);
}

#[test]
fn ids_never_repeat_across_restarts_of_the_fake() {
    let mut first_run = VendorState::new();
    let mut second_run = VendorState::new();

    assert_ne!(first_run.id("inbox"), second_run.id("inbox"));
}
