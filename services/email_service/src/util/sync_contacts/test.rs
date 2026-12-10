use std::sync::Mutex;

use serde_json::{Value, json};
use {
    macro_event_broker_core::EventBrokerError, macro_event_broker_core::MacroEvent,
    macro_event_broker_core::MacroEventBroker,
};

use super::*;
use crate::outbound::inbox_source::recording::{Recorded, RecordingContactLists};

#[derive(Clone, Debug)]
struct PublishedEvent {
    topic: String,
    key: String,
    envelope: Value,
}

#[derive(Default)]
struct RecordingEventBroker {
    published: Mutex<Vec<PublishedEvent>>,
}

impl MacroEventBroker for RecordingEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.published
            .lock()
            .expect("published events lock should not be poisoned")
            .push(PublishedEvent {
                topic: event.topic().to_string(),
                key: event.key().to_string(),
                envelope: serde_json::to_value(event.event())?,
            });

        Ok(tokio::spawn(async { Ok(()) }))
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|owner@example.com".to_string()).expect("valid owner")
}

fn thread_ids(count: usize) -> Vec<Uuid> {
    (1..=count)
        .map(|value| Uuid::from_u128(value as u128))
        .collect()
}

fn assert_published_batches(thread_count: usize, expected_batch_sizes: &[usize]) {
    let broker = RecordingEventBroker::default();
    let link_id = Uuid::from_u128(u128::MAX);
    let owner = owner();
    let thread_ids = thread_ids(thread_count);

    publish_thread_reindex_batches(&broker, link_id, &owner, &thread_ids);

    let published = broker
        .published
        .lock()
        .expect("published events lock should not be poisoned");
    let actual_batch_sizes: Vec<usize> = published
        .iter()
        .map(|event| {
            event.envelope["metadata"]["thread_ids"]
                .as_array()
                .expect("thread_ids should be an array")
                .len()
        })
        .collect();
    assert_eq!(actual_batch_sizes, expected_batch_sizes);

    let published_thread_ids: Vec<Uuid> = published
        .iter()
        .flat_map(|event| {
            assert_eq!(event.topic, "macro.email");
            assert_eq!(event.key, link_id.to_string());
            assert_eq!(event.envelope["schema_version"], json!(1));
            assert_eq!(
                event.envelope["event_type"],
                json!("email.threads_reindex_requested")
            );
            assert_eq!(
                event.envelope["metadata"]["link_id"],
                json!(link_id.to_string())
            );
            assert_eq!(
                event.envelope["metadata"]["owner"],
                json!(owner.to_string())
            );
            assert_eq!(
                event.envelope["metadata"]["reason"],
                json!("contacts_changed")
            );

            let batch = event.envelope["metadata"]["thread_ids"]
                .as_array()
                .expect("thread_ids should be an array");
            assert!(!batch.is_empty());
            assert!(batch.len() <= REINDEX_BATCH_SIZE);

            batch.iter().map(|thread_id| {
                Uuid::parse_str(thread_id.as_str().expect("thread id should be a string"))
                    .expect("thread id should be a UUID")
            })
        })
        .collect();

    assert_eq!(published_thread_ids, thread_ids);
}

fn other_contact(email: Option<&str>, name: Option<&str>) -> Contact {
    Contact {
        id: Uuid::from_u128(1),
        link_id: Uuid::from_u128(2),
        name: name.map(str::to_owned),
        email_address: email.map(str::to_owned),
        original_photo_url: None,
        sfs_photo_url: None,
    }
}

#[test]
fn other_contact_at_a_shared_sender_address_keeps_no_name() {
    let contact = normalize_other_contact(other_contact(
        Some("notifications@cal.com"),
        Some("Nathan Flurry"),
    ));

    assert_eq!(contact.name, None);
    assert_eq!(
        contact.email_address.as_deref(),
        Some("notifications@cal.com")
    );
}

#[test]
fn other_contact_at_a_personal_address_keeps_its_name() {
    let contact = normalize_other_contact(other_contact(
        Some("nathan@example.com"),
        Some("Nathan Flurry"),
    ));

    assert_eq!(contact.name.as_deref(), Some("Nathan Flurry"));
}

#[test]
fn other_contact_drops_the_relay_suffix_from_its_name() {
    let contact = normalize_other_contact(other_contact(
        Some("nathan@example.com"),
        Some("Nathan Flurry via Cal.com"),
    ));

    assert_eq!(contact.name.as_deref(), Some("Nathan Flurry"));
}

#[test]
fn other_contact_without_an_address_is_left_alone() {
    let contact = normalize_other_contact(other_contact(None, Some("Nathan Flurry")));

    assert_eq!(contact.name.as_deref(), Some("Nathan Flurry"));
}

#[tokio::test]
async fn publishes_no_batches_for_zero_threads() {
    assert_published_batches(0, &[]);
}

#[tokio::test]
async fn publishes_one_batch_for_one_thread() {
    assert_published_batches(1, &[1]);
}

#[tokio::test]
async fn publishes_one_full_batch_for_fifty_threads() {
    assert_published_batches(50, &[50]);
}

#[tokio::test]
async fn publishes_a_second_batch_for_fifty_one_threads() {
    assert_published_batches(51, &[50, 1]);
}

#[tokio::test]
async fn publishes_ordered_bounded_batches_for_larger_inputs() {
    assert_published_batches(137, &[50, 50, 37]);
}

fn link_for(macro_id: &str, email: &str) -> Link {
    let macro_id = MacroUserIdStr::try_from(macro_id.to_string()).expect("valid macro id");
    let email_address = macro_user_id::email::EmailStr::try_from(email.to_string()).expect("email");
    Link {
        id: Uuid::nil(),
        is_primary: Link::derive_is_primary(&macro_id, &email_address),
        macro_id,
        fusionauth_user_id: "fa".to_string(),
        email_address,
        provider: email_types::service::link::UserProvider::Gmail,
        is_sync_active: true,
        needs_reauth: false,
        last_sync_error_at: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

#[test]
fn address_book_contacts_cover_saved_contacts_and_skip_noise() {
    let contacts = vec![
        other_contact(Some("Alice@Example.com"), Some("Alice")),
        other_contact(Some("alice@example.com"), Some("Alice again")),
        other_contact(Some("owner@example.com"), Some("Me")),
        other_contact(Some("noreply@example.com"), None),
        other_contact(Some("   "), None),
        other_contact(None, Some("No address")),
        other_contact(Some("Alice+News@example.com"), Some("Alice")),
        other_contact(Some("friend@example.org"), Some("Friend")),
    ];

    let contacts: Vec<String> = address_book_contacts(&contacts)
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        contacts,
        vec![
            "macro|alice@example.com",
            "macro|owner@example.com",
            "macro|alice+news@example.com",
            "macro|friend@example.org"
        ]
    );
}

#[tokio::test]
async fn the_address_book_is_connected_and_joins_the_owners_list_for_this_inbox() {
    let link = link_for("macro|owner@example.com", "owner@example.com");
    let ingress = RecordingContactLists::default();

    connect_address_book(
        &ingress,
        &link,
        &[
            other_contact(Some("friend@example.com"), Some("Friend")),
            other_contact(Some("noreply@example.com"), None),
        ],
    )
    .await
    .unwrap();

    let friend = MacroUserIdStr::try_from_email("friend@example.com").unwrap();
    assert_eq!(
        ingress.calls(),
        [
            Recorded::Connections(vec![ContactConnection::new(
                link.macro_id.clone(),
                friend.clone()
            )]),
            Recorded::InboxContacts(inbox_source(&link), vec![friend]),
        ]
    );
}

#[tokio::test]
async fn an_address_book_with_no_people_publishes_nothing() {
    let link = link_for("macro|owner@example.com", "owner@example.com");
    let ingress = RecordingContactLists::failing();

    connect_address_book(
        &ingress,
        &link,
        &[other_contact(Some("noreply@example.com"), None)],
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_failed_publish_fails_the_address_book_step() {
    let link = link_for("macro|owner@example.com", "owner@example.com");
    let ingress = RecordingContactLists::failing();

    let error = connect_address_book(
        &ingress,
        &link,
        &[other_contact(Some("friend@example.com"), None)],
    )
    .await
    .unwrap_err();

    assert!(format!("{error:#}").contains("Unable to connect address book contacts"));
}
