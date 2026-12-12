use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crm_core::record_changes::{ChangedRecord, RecordChanges};
use entity_kind::Entity;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use soup_realtime_core::models::{
    Delivery, Patch, SharedAccess, SoupRealtimeMessage, SoupRealtimePatch,
};
use soup_realtime_core::ports::{SoupRealtimePublisher, SoupRealtimeService, UserAccessExpander};
use soup_realtime_core::service::SoupRealtimeServiceImpl;
use tokio_util::task::TaskTracker;
use uuid::Uuid;

use super::{SoupCrmRecordChanges, record_entity};

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{name}@example.com")).expect("valid user id")
}

/// Who can see each record; a test changes it as a write would. Also keeps
/// whose current accessors were read, in order.
#[derive(Clone, Default)]
struct Audiences(
    Arc<Mutex<HashMap<Entity<'static>, Vec<MacroUserIdStr<'static>>>>>,
    Arc<Mutex<Vec<Entity<'static>>>>,
);

impl Audiences {
    fn set(&self, record: ChangedRecord, users: &[&str]) {
        self.0.lock().expect("audiences lock").insert(
            record_entity(record),
            users.iter().map(|name| user(name)).collect(),
        );
    }

    fn of(&self, entity: &Entity<'static>) -> Vec<MacroUserIdStr<'static>> {
        self.0
            .lock()
            .expect("audiences lock")
            .get(entity)
            .cloned()
            .unwrap_or_default()
    }
}

impl UserAccessExpander for Audiences {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        Ok(entities
            .iter()
            .map(|entity| SharedAccess {
                entities: vec![entity.clone()],
                users: self.of(entity),
            })
            .filter(|access| !access.users.is_empty())
            .collect())
    }

    async fn current_accessors(
        &self,
        entity: &Entity<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.1.lock().expect("reads lock").push(entity.clone());
        Ok(self.of(entity))
    }
}

#[derive(Clone, Default)]
struct Recorded(Arc<Mutex<Vec<SoupRealtimeMessage>>>);

impl SoupRealtimePublisher for Recorded {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.0.lock().expect("recorded lock").push(message);
        Ok(())
    }
}

/// The realtime service, with the size of each batch it was handed.
struct Counted(SoupRealtimeServiceImpl, Arc<Mutex<Vec<usize>>>);

impl SoupRealtimeService for Counted {
    async fn notify_users(&self, patches: Vec<SoupRealtimePatch>) -> Result<Delivery, Report> {
        self.1.lock().expect("batches lock").push(patches.len());
        self.0.notify_users(patches).await
    }
}

struct Harness {
    audiences: Audiences,
    published: Recorded,
    batches: Arc<Mutex<Vec<usize>>>,
    tasks: TaskTracker,
    changes: SoupCrmRecordChanges<Counted, Audiences>,
}

impl Harness {
    fn new() -> Self {
        let audiences = Audiences::default();
        let published = Recorded::default();
        let tasks = TaskTracker::new();
        let batches = Arc::new(Mutex::new(Vec::new()));
        let changes = SoupCrmRecordChanges::new(
            Arc::new(Counted(
                SoupRealtimeServiceImpl::new(audiences.clone(), published.clone()),
                batches.clone(),
            )),
            Arc::new(audiences.clone()),
            tasks.clone(),
        );
        Self {
            audiences,
            published,
            batches,
            tasks,
            changes,
        }
    }

    /// Every message sent, as (recipient, patch), sorted.
    async fn published(self) -> Vec<(String, Patch<Entity<'static>>)> {
        self.tasks.close();
        self.tasks.wait().await;
        let mut published = self
            .published
            .0
            .lock()
            .expect("recorded lock")
            .iter()
            .map(|message| (message.user_id.as_ref().to_string(), message.patch.clone()))
            .collect::<Vec<_>>();
        published.sort_by(|left, right| format!("{left:?}").cmp(&format!("{right:?}")));
        published
    }
}

fn sent(name: &str, patch: Patch<Entity<'static>>) -> (String, Patch<Entity<'static>>) {
    (user(name).as_ref().to_string(), patch)
}

fn sorted(
    mut messages: Vec<(String, Patch<Entity<'static>>)>,
) -> Vec<(String, Patch<Entity<'static>>)> {
    messages.sort_by(|left, right| format!("{left:?}").cmp(&format!("{right:?}")));
    messages
}

#[tokio::test]
async fn a_changed_contact_reaches_the_people_who_can_see_it() {
    let contact = ChangedRecord::Contact(Uuid::from_u128(1));
    let harness = Harness::new();
    harness.audiences.set(contact, &["viewer"]);

    harness.changes.record_changed(contact);

    assert_eq!(
        harness.published().await,
        vec![sent("viewer", Patch::Updated(record_entity(contact)))]
    );
}

#[tokio::test]
async fn a_changed_company_reaches_the_people_who_can_see_it() {
    let company = ChangedRecord::Company(Uuid::from_u128(2));
    let harness = Harness::new();
    harness.audiences.set(company, &["viewer"]);

    harness.changes.record_changed(company);

    assert_eq!(
        harness.published().await,
        vec![sent("viewer", Patch::Updated(record_entity(company)))]
    );
}

#[tokio::test]
async fn every_person_a_deletion_leaves_reaches_the_people_who_can_see_them() {
    let harness = Harness::new();
    let people = (0..450)
        .map(|n| ChangedRecord::Contact(Uuid::from_u128(5_000 + n)))
        .collect::<Vec<_>>();
    for person in &people {
        harness.audiences.set(*person, &["viewer"]);
    }

    harness.changes.records_changed(people.clone());

    let batches = harness.batches.clone();
    assert_eq!(
        harness.published().await,
        sorted(
            people
                .iter()
                .map(|person| sent("viewer", Patch::Updated(record_entity(*person))))
                .collect()
        )
    );
    assert_eq!(*batches.lock().unwrap(), [200, 200, 50]);
}

#[tokio::test]
async fn an_archive_tells_who_lost_sight_to_drop_it_and_who_kept_it_to_show_it() {
    let company = ChangedRecord::Company(Uuid::from_u128(3));
    let person = ChangedRecord::Contact(Uuid::from_u128(4));
    let hidden_before = ChangedRecord::Contact(Uuid::from_u128(5));
    let harness = Harness::new();
    harness.audiences.set(company, &["admin", "member"]);
    harness.audiences.set(person, &["admin", "member"]);
    harness.audiences.set(hidden_before, &["admin"]);

    let records = vec![company, person, hidden_before];
    let viewers_before = harness.changes.viewers(&records).await;
    // The archive leaves the records to admins; the member never saw the already archived person.
    for record in &records {
        harness.audiences.set(*record, &["admin"]);
    }
    harness.changes.visibility_changed(records, viewers_before);

    assert_eq!(
        harness.published().await,
        sorted(vec![
            sent("admin", Patch::Updated(record_entity(company))),
            sent("admin", Patch::Updated(record_entity(person))),
            sent("admin", Patch::Updated(record_entity(hidden_before))),
            sent("member", Patch::Deleted(record_entity(company))),
            sent("member", Patch::Deleted(record_entity(person))),
        ])
    );
}

#[tokio::test]
async fn a_restore_shows_the_records_to_everyone_who_can_see_them_again() {
    let company = ChangedRecord::Company(Uuid::from_u128(6));
    let person = ChangedRecord::Contact(Uuid::from_u128(7));
    let harness = Harness::new();
    harness.audiences.set(company, &["admin", "member"]);
    harness.audiences.set(person, &["admin", "member"]);

    harness
        .changes
        .visibility_changed(vec![company, person], Vec::new());

    assert_eq!(
        harness.published().await,
        sorted(vec![
            sent("admin", Patch::Updated(record_entity(company))),
            sent("admin", Patch::Updated(record_entity(person))),
            sent("member", Patch::Updated(record_entity(company))),
            sent("member", Patch::Updated(record_entity(person))),
        ])
    );
}

#[tokio::test]
async fn an_archive_of_more_records_than_one_batch_tells_every_one() {
    let harness = Harness::new();
    let records = (0..450)
        .map(|n| ChangedRecord::Contact(Uuid::from_u128(1_000 + n)))
        .collect::<Vec<_>>();
    for record in &records {
        harness.audiences.set(*record, &["admin", "member"]);
    }
    let viewers_before = harness.changes.viewers(&records).await;
    for record in &records {
        harness.audiences.set(*record, &["admin"]);
    }
    harness
        .changes
        .visibility_changed(records.clone(), viewers_before);

    let published = harness.published().await;
    assert_eq!(published.len(), records.len() * 2);
    for record in &records {
        assert!(published.contains(&sent("member", Patch::Deleted(record_entity(*record)))));
        assert!(published.contains(&sent("admin", Patch::Updated(record_entity(*record)))));
    }
}

#[tokio::test]
async fn a_company_made_private_tells_who_lost_it_to_drop_it_and_all_its_people() {
    let company_id = Uuid::from_u128(8);
    let company = ChangedRecord::Company(company_id);
    let people = (0..450)
        .map(|n| Uuid::from_u128(2_000 + n))
        .collect::<Vec<_>>();
    let harness = Harness::new();
    let audiences = harness.audiences.clone();
    harness.audiences.set(company, &["owner"]);
    for person in &people {
        harness
            .audiences
            .set(ChangedRecord::Contact(*person), &["owner"]);
    }

    harness.changes.company_visibility_changed(
        company_id,
        people.clone(),
        vec![user("owner"), user("member")],
    );

    let published = harness.published().await;
    assert_eq!(published.len(), (people.len() + 1) * 2);
    assert!(published.contains(&sent("member", Patch::Deleted(record_entity(company)))));
    assert!(published.contains(&sent("owner", Patch::Updated(record_entity(company)))));
    for person in &people {
        let person = record_entity(ChangedRecord::Contact(*person));
        assert!(published.contains(&sent("member", Patch::Deleted(person.clone()))));
        assert!(published.contains(&sent("owner", Patch::Updated(person))));
    }
    // Its people follow the company, so only the company's access is read.
    let reads = audiences.1.lock().expect("reads lock").clone();
    assert!(!reads.is_empty());
    assert!(reads.iter().all(|entity| *entity == record_entity(company)));
}

#[tokio::test]
async fn a_company_shared_again_before_delivery_takes_nothing_from_its_former_viewers() {
    let company_id = Uuid::from_u128(9);
    let company = ChangedRecord::Company(company_id);
    let person = ChangedRecord::Contact(Uuid::from_u128(10));
    let harness = Harness::new();
    harness.audiences.set(company, &["owner", "member"]);
    harness.audiences.set(person, &["owner", "member"]);

    harness.changes.company_visibility_changed(
        company_id,
        vec![Uuid::from_u128(10)],
        vec![user("owner"), user("member")],
    );

    assert_eq!(
        harness.published().await,
        sorted(vec![
            sent("member", Patch::Updated(record_entity(company))),
            sent("member", Patch::Updated(record_entity(person))),
            sent("owner", Patch::Updated(record_entity(company))),
            sent("owner", Patch::Updated(record_entity(person))),
        ])
    );
}
