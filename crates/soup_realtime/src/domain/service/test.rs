use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use macro_user_id::user_id::MacroUserIdStr;
use model_entity::{Entity, EntityType};

use super::*;
use crate::domain::models::SharedAccess;
use crate::domain::ports::{SoupRealtimeConsumer, SoupRealtimePublisher, UserAccessExpander};

const DOCUMENT_ID: &str = "00000000-0000-0000-0000-000000000001";
const OTHER_DOCUMENT_ID: &str = "00000000-0000-0000-0000-000000000002";

struct FakeAccessExpander {
    users: Vec<MacroUserIdStr<'static>>,
    fail: bool,
    calls: Arc<AtomicUsize>,
    entities: Arc<Mutex<Vec<Entity<'static>>>>,
    /// Entities whose accessors were read now, in call order.
    member_reads: Arc<Mutex<Vec<String>>>,
}

impl UserAccessExpander for FakeAccessExpander {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.entities
            .lock()
            .expect("access entities lock")
            .extend_from_slice(entities);
        if self.fail {
            Err(rootcause::report!("access unavailable"))
        } else {
            Ok(vec![SharedAccess {
                entities: entities.to_vec(),
                users: self.users.clone(),
            }])
        }
    }

    async fn current_accessors(
        &self,
        entity: &Entity<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.member_reads
            .lock()
            .expect("member reads lock")
            .push(entity.entity_id.to_string());
        if self.fail {
            Err(rootcause::report!("members unavailable"))
        } else {
            Ok(self.users.clone())
        }
    }
}

/// Resolves each entity to its own users, as entities with mixed access do.
struct PerEntityAccessExpander {
    users_by_entity: HashMap<Entity<'static>, Vec<MacroUserIdStr<'static>>>,
    calls: Arc<AtomicUsize>,
}

impl UserAccessExpander for PerEntityAccessExpander {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(entities
            .iter()
            .filter_map(|entity| {
                self.users_by_entity.get(entity).map(|users| SharedAccess {
                    entities: vec![entity.clone()],
                    users: users.clone(),
                })
            })
            .collect())
    }

    async fn current_accessors(
        &self,
        entity: &Entity<'static>,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        Ok(self
            .users_by_entity
            .get(entity)
            .cloned()
            .unwrap_or_default())
    }
}

struct FakeRealtimeConsumer {
    messages: Mutex<VecDeque<Result<SoupRealtimeMessage, Report>>>,
    calls: Arc<AtomicUsize>,
}

impl SoupRealtimeConsumer for FakeRealtimeConsumer {
    async fn recv(&self) -> Result<SoupRealtimeMessage, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.messages
            .lock()
            .expect("consumer messages lock")
            .pop_front()
            .unwrap_or_else(|| Err(rootcause::report!("consumer stopped")))
    }
}

struct FakePublisher {
    messages: Arc<Mutex<Vec<SoupRealtimeMessage>>>,
    fail_users: HashSet<String>,
}

impl SoupRealtimePublisher for FakePublisher {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        let should_fail = self.fail_users.contains(message.user_id.as_ref());
        self.messages.lock().expect("messages lock").push(message);
        if should_fail {
            Err(rootcause::report!("publisher unavailable"))
        } else {
            Ok(())
        }
    }
}

struct GatedPublisher {
    messages: Arc<Mutex<Vec<SoupRealtimeMessage>>>,
    permits: Arc<tokio::sync::Semaphore>,
}

impl SoupRealtimePublisher for GatedPublisher {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.messages.lock().expect("messages lock").push(message);
        self.permits
            .acquire()
            .await
            .expect("gate remains open")
            .forget();
        Ok(())
    }
}

struct GatedHarness {
    service: Arc<SoupRealtimeServiceImpl>,
    messages: Arc<Mutex<Vec<SoupRealtimeMessage>>>,
    permits: Arc<tokio::sync::Semaphore>,
}

fn gated_service() -> GatedHarness {
    let messages = Arc::new(Mutex::new(Vec::new()));
    let permits = Arc::new(tokio::sync::Semaphore::new(0));
    let service = SoupRealtimeServiceImpl::new(
        FakeAccessExpander {
            users: vec![user("one")],
            fail: false,
            calls: Arc::new(AtomicUsize::new(0)),
            entities: Arc::new(Mutex::new(Vec::new())),
            member_reads: Arc::new(Mutex::new(Vec::new())),
        },
        GatedPublisher {
            messages: messages.clone(),
            permits: permits.clone(),
        },
    );
    GatedHarness {
        service: Arc::new(service),
        messages,
        permits,
    }
}

#[tokio::test]
async fn full_queue_waits_for_capacity_and_acknowledges_only_completed_publications() {
    let GatedHarness {
        service,
        messages,
        permits,
    } = gated_service();
    let request_count = BACKGROUND_CHANNEL_SIZE + 2;
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..request_count {
        let service = Arc::clone(&service);
        tasks.spawn(async move {
            service
                .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
                .await
        });
    }

    wait_until(|| {
        service.sender.capacity() == 0 && !messages.lock().expect("messages lock").is_empty()
    })
    .await;
    assert!(
        tasks.try_join_next().is_none(),
        "no enqueue is acknowledged as delivery"
    );
    assert_eq!(messages.lock().expect("messages lock").len(), 1);

    permits.add_permits(request_count);
    tokio::time::timeout(Duration::from_secs(5), async {
        while let Some(result) = tasks.join_next().await {
            result
                .expect("notification task joins")
                .expect("patch is published");
        }
    })
    .await
    .expect("burst drains without dropping patches");
    assert_eq!(messages.lock().expect("messages lock").len(), request_count);
}

#[tokio::test]
async fn worker_stopping_during_publication_returns_an_error() {
    let GatedHarness {
        service, messages, ..
    } = gated_service();
    let task = tokio::spawn({
        let service = Arc::clone(&service);
        async move {
            service
                .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
                .await
        }
    });
    wait_until(|| !messages.lock().expect("messages lock").is_empty()).await;
    service._bg.abort();

    let error = task
        .await
        .expect("notification task joins")
        .expect_err("worker stopped");
    assert!(
        error
            .to_string()
            .contains("worker stopped before completing patch")
    );
}

#[tokio::test]
async fn closed_worker_queue_returns_an_error() {
    let harness = harness(Vec::new(), false, HashSet::new());
    harness.service._bg.abort();
    wait_until(|| harness.service.sender.is_closed()).await;

    let error = harness
        .service
        .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
        .await
        .expect_err("worker unavailable");
    assert!(error.to_string().contains("worker unavailable"));
}

struct Harness {
    service: SoupRealtimeServiceImpl,
    access_calls: Arc<AtomicUsize>,
    access_entities: Arc<Mutex<Vec<Entity<'static>>>>,
    member_reads: Arc<Mutex<Vec<String>>>,
    messages: Arc<Mutex<Vec<SoupRealtimeMessage>>>,
}

async fn wait_until(mut condition: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(1), async {
        while !condition() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("background worker completes");
}

fn user(local: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{local}@example.com")).expect("valid user id")
}

fn document(id: &str) -> Entity<'static> {
    EntityType::Document.with_entity_string(id.to_string())
}

fn channel(id: &str) -> Entity<'static> {
    EntityType::Channel.with_entity_string(id.to_string())
}

fn updated_document() -> Patch<Entity<'static>> {
    Patch::Updated(document(DOCUMENT_ID))
}

fn harness(
    users: Vec<MacroUserIdStr<'static>>,
    access_fails: bool,
    fail_users: HashSet<String>,
) -> Harness {
    let access_calls = Arc::new(AtomicUsize::new(0));
    let access_entities = Arc::new(Mutex::new(Vec::new()));
    let member_reads = Arc::new(Mutex::new(Vec::new()));
    let messages = Arc::new(Mutex::new(Vec::new()));
    let service = SoupRealtimeServiceImpl::new(
        FakeAccessExpander {
            users,
            fail: access_fails,
            calls: access_calls.clone(),
            entities: access_entities.clone(),
            member_reads: member_reads.clone(),
        },
        FakePublisher {
            messages: messages.clone(),
            fail_users,
        },
    );
    Harness {
        service,
        access_calls,
        access_entities,
        member_reads,
        messages,
    }
}

#[tokio::test(start_paused = true)]
async fn imported_channel_uses_current_membership_instead_of_the_cached_audience() {
    let member = user("member");
    let h = harness(vec![member.clone()], false, HashSet::new());
    let channel = EntityType::Channel.with_entity_str(DOCUMENT_ID);
    let delivery = h
        .service
        .notify_users(vec![SoupRealtimePatch::for_current_channel_members(
            channel.clone(),
        )])
        .await
        .unwrap();
    assert_eq!(h.access_calls.load(Ordering::SeqCst), 0);
    assert_eq!(h.member_reads.lock().unwrap().as_slice(), [DOCUMENT_ID]);
    assert_eq!(delivery.publish_count, 1);
    assert_eq!(
        h.messages.lock().unwrap().as_slice(),
        [SoupRealtimeMessage::new(member, Patch::Updated(channel))]
    );
}

#[tokio::test(start_paused = true)]
async fn consumer_service_distributes_patches_only_to_their_users() {
    let one = user("one");
    let two = user("two");
    let one_patch = Patch::Updated(document(DOCUMENT_ID));
    let two_patch = Patch::Deleted(document(OTHER_DOCUMENT_ID));
    let receive_calls = Arc::new(AtomicUsize::new(0));
    let consumer = FakeRealtimeConsumer {
        messages: Mutex::new(VecDeque::from([
            Err(rootcause::report!("transient receive failure")),
            Ok(SoupRealtimeMessage::new(one.clone(), one_patch.clone())),
            Ok(SoupRealtimeMessage::new(two.clone(), two_patch.clone())),
        ])),
        calls: Arc::clone(&receive_calls),
    };
    let service = Arc::new(SoupRealtimeConsumerService::new(consumer));
    let mut one_first = service.subscribe(one.clone());
    let mut one_second = service.subscribe(one);
    let mut two_receiver = service.subscribe(two);

    let run_error = tokio::spawn({
        let service = Arc::clone(&service);
        async move { service.run().await }
    })
    .await
    .expect("consumer task joins")
    .expect_err("fake consumer eventually stops");
    assert!(run_error.to_string().contains("failed to receive"));
    assert_eq!(
        receive_calls.load(Ordering::SeqCst),
        3 + MAX_RECEIVE_ATTEMPTS,
        "a successful patch resets the receive retry strategy"
    );

    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), one_first.recv())
            .await
            .expect("first subscription receives")
            .expect("subscription remains open"),
        one_patch
    );
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), one_second.recv())
            .await
            .expect("second subscription receives")
            .expect("subscription remains open"),
        one_patch
    );
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(1), two_receiver.recv())
            .await
            .expect("other user subscription receives")
            .expect("subscription remains open"),
        two_patch
    );
}

#[tokio::test]
async fn zero_users_skips_publication() {
    let harness = harness(Vec::new(), false, HashSet::new());

    harness
        .service
        .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
        .await
        .expect("patch is processed");

    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 1);
    assert!(harness.messages.lock().expect("messages lock").is_empty());
}

#[tokio::test]
async fn recipient_expansion_can_use_a_different_entity_from_the_patch() {
    let recipient = user("one");
    let harness = harness(vec![recipient], false, HashSet::new());
    let channel = EntityType::Channel.with_entity_string(OTHER_DOCUMENT_ID.to_string());

    harness
        .service
        .notify_users(vec![SoupRealtimePatch::new(
            updated_document(),
            channel.clone(),
        )])
        .await
        .expect("patch is published");

    assert_eq!(
        harness
            .access_entities
            .lock()
            .expect("access entities lock")
            .as_slice(),
        &[channel]
    );
}

#[tokio::test]
async fn updated_and_deleted_patches_are_published_unchanged() {
    for patch in [
        Patch::Updated(document(DOCUMENT_ID)),
        Patch::Deleted(document(DOCUMENT_ID)),
    ] {
        let recipient = user("one");
        let harness = harness(vec![recipient.clone()], false, HashSet::new());

        harness
            .service
            .notify_users(vec![SoupRealtimePatch::for_entity(patch.clone())])
            .await
            .expect("patch is published");
        let messages = harness.messages.lock().expect("messages lock");
        assert_eq!(
            messages.as_slice(),
            &[SoupRealtimeMessage::new(recipient, patch)]
        );
    }
}

#[tokio::test]
async fn a_patch_only_for_named_users_skips_current_accessors() {
    let harness = harness(vec![user("member")], false, HashSet::new());
    let for_members = Patch::Updated(document(DOCUMENT_ID));
    let for_removed = Patch::Deleted(document(DOCUMENT_ID));

    let delivery = harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(for_members.clone()),
            SoupRealtimePatch::only_for(for_removed.clone(), vec![user("removed")]),
        ])
        .await
        .expect("patches are published");

    let messages = harness.messages.lock().expect("messages lock").clone();
    assert_eq!(
        messages,
        vec![
            SoupRealtimeMessage::new(user("member"), for_members),
            SoupRealtimeMessage::new(user("removed"), for_removed),
        ]
    );
    assert_eq!(delivery.publish_count, 2);
    // Only the members' patch has an access source to look up.
    assert_eq!(
        *harness
            .access_entities
            .lock()
            .expect("access entities lock"),
        vec![document(DOCUMENT_ID)]
    );
}

#[tokio::test]
async fn a_former_member_added_back_hears_only_the_members_patch() {
    // "back" was removed and added again before the removal was consumed;
    // "gone" is still removed. The roster read now lists "back" again.
    let harness = harness(vec![user("member"), user("back")], false, HashSet::new());
    let for_members = Patch::Updated(channel(DOCUMENT_ID));
    let for_removed = Patch::Deleted(channel(DOCUMENT_ID));

    let delivery = harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(for_members.clone()),
            SoupRealtimePatch::only_for_former_accessors(
                for_removed.clone(),
                vec![user("back"), user("gone")],
            ),
        ])
        .await
        .expect("patches are published");

    let messages = harness.messages.lock().expect("messages lock").clone();
    assert_eq!(
        messages,
        vec![
            SoupRealtimeMessage::new(user("back"), for_members.clone()),
            SoupRealtimeMessage::new(user("member"), for_members),
            SoupRealtimeMessage::new(user("gone"), for_removed),
        ]
    );
    assert_eq!(delivery.publish_count, 3);
    assert_eq!(
        delivery.recipient_sets,
        HashSet::from([vec![user("back"), user("member")], vec![user("gone")]])
    );
    // One roster read now serves both patches; the cached lookup is not used.
    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        *harness.member_reads.lock().expect("member reads lock"),
        vec![DOCUMENT_ID.to_string()]
    );
}

#[tokio::test]
async fn former_accessors_of_a_granted_entity_are_checked_against_its_accessors_now() {
    // "back" lost access and was given it again before the event was consumed;
    // "gone" is still unshared. The document's accessors are read now, once,
    // and answer for both patches; the possibly stale lookup is not asked.
    let harness = harness(vec![user("member"), user("back")], false, HashSet::new());
    let for_current = Patch::Updated(document(DOCUMENT_ID));
    let for_former = Patch::Deleted(document(DOCUMENT_ID));

    let delivery = harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(for_current.clone()),
            SoupRealtimePatch::only_for_former_accessors(
                for_former.clone(),
                vec![user("back"), user("gone")],
            ),
        ])
        .await
        .expect("patches are published");

    let messages = harness.messages.lock().expect("messages lock").clone();
    assert_eq!(
        messages,
        vec![
            SoupRealtimeMessage::new(user("back"), for_current.clone()),
            SoupRealtimeMessage::new(user("member"), for_current),
            SoupRealtimeMessage::new(user("gone"), for_former),
        ]
    );
    assert_eq!(delivery.publish_count, 3);
    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        *harness.member_reads.lock().expect("member reads lock"),
        vec![DOCUMENT_ID.to_string()]
    );
}

#[tokio::test]
async fn former_accessors_alone_still_read_the_accessors_now() {
    // No patch for the current accessors shares the batch, yet the former
    // accessors' patch must still leave out anyone who can see it again.
    let harness = harness(vec![user("back")], false, HashSet::new());
    let for_former = Patch::Deleted(document(DOCUMENT_ID));

    harness
        .service
        .notify_users(vec![SoupRealtimePatch::only_for_former_accessors(
            for_former.clone(),
            vec![user("back"), user("gone")],
        )])
        .await
        .expect("patches are published");

    assert_eq!(
        harness.messages.lock().expect("messages lock").clone(),
        vec![SoupRealtimeMessage::new(user("gone"), for_former)]
    );
    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        *harness.member_reads.lock().expect("member reads lock"),
        vec![DOCUMENT_ID.to_string()]
    );
}

#[tokio::test]
async fn a_channel_named_by_several_removals_is_read_once_and_other_sources_use_the_lookup() {
    let harness = harness(vec![user("member")], false, HashSet::new());

    harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(channel(DOCUMENT_ID)),
                vec![user("one")],
            ),
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(channel(DOCUMENT_ID)),
                vec![user("two")],
            ),
            SoupRealtimePatch::for_entity(Patch::Updated(document(OTHER_DOCUMENT_ID))),
        ])
        .await
        .expect("patches are published");

    assert_eq!(
        *harness.member_reads.lock().expect("member reads lock"),
        vec![DOCUMENT_ID.to_string()]
    );
    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        *harness
            .access_entities
            .lock()
            .expect("access entities lock"),
        vec![document(OTHER_DOCUMENT_ID)]
    );
}

#[tokio::test]
async fn a_failed_roster_read_fails_the_batch_before_publishing() {
    let harness = harness(vec![user("member")], true, HashSet::new());

    let result = harness
        .service
        .notify_users(vec![SoupRealtimePatch::only_for_former_accessors(
            Patch::Deleted(channel(DOCUMENT_ID)),
            vec![user("gone")],
        )])
        .await;

    assert!(result.is_err());
    assert!(harness.messages.lock().expect("messages lock").is_empty());
}

#[tokio::test]
async fn an_audience_is_counted_only_as_the_patches_received_it() {
    let harness = harness(vec![user("one"), user("two")], false, HashSet::new());

    let delivery = harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(Patch::Updated(document(DOCUMENT_ID))),
            SoupRealtimePatch::for_entity(Patch::Updated(document(OTHER_DOCUMENT_ID))),
            SoupRealtimePatch::for_entity(Patch::Updated(channel(DOCUMENT_ID))),
            SoupRealtimePatch::for_entity(Patch::Deleted(channel(DOCUMENT_ID))),
            SoupRealtimePatch::only_for_former_accessors(
                Patch::Deleted(channel(DOCUMENT_ID)),
                vec![user("gone")],
            ),
        ])
        .await
        .expect("patches are published");

    assert_eq!(delivery.publish_count, 9);
    assert_eq!(
        delivery.recipient_sets,
        HashSet::from([vec![user("one"), user("two")], vec![user("gone")]])
    );
}

#[tokio::test]
async fn a_roster_sent_only_with_named_users_counts_as_the_merged_audience() {
    // An add: the roster's members and the added user receive one patch.
    let harness = harness(vec![user("one")], false, HashSet::new());

    let delivery = harness
        .service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(Patch::Updated(channel(DOCUMENT_ID)))
                .with_named_recipients(vec![user("new")]),
        ])
        .await
        .expect("patch is published");

    assert_eq!(delivery.publish_count, 2);
    assert_eq!(
        delivery.recipient_sets,
        HashSet::from([vec![user("new"), user("one")]])
    );
}

#[tokio::test]
async fn a_patch_that_reaches_no_one_adds_no_recipient_set() {
    let harness = harness(vec![user("back")], false, HashSet::new());

    let delivery = harness
        .service
        .notify_users(vec![SoupRealtimePatch::only_for_former_accessors(
            Patch::Deleted(channel(DOCUMENT_ID)),
            vec![user("back")],
        )])
        .await
        .expect("nothing to publish");

    assert_eq!(delivery.publish_count, 0);
    assert!(delivery.recipient_sets.is_empty());
}

#[tokio::test]
async fn a_batch_of_patches_only_for_named_users_looks_up_no_access() {
    let harness = harness(vec![user("member")], false, HashSet::new());
    let patch = Patch::Deleted(document(DOCUMENT_ID));

    harness
        .service
        .notify_users(vec![SoupRealtimePatch::only_for(
            patch.clone(),
            vec![user("removed")],
        )])
        .await
        .expect("patch is published");

    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 0);
    assert_eq!(
        *harness.messages.lock().expect("messages lock"),
        vec![SoupRealtimeMessage::new(user("removed"), patch)]
    );
}

#[tokio::test]
async fn named_recipients_receive_the_patch_without_current_access() {
    let patch = Patch::Deleted(document(DOCUMENT_ID));
    for (current, named, expected) in [
        (Vec::new(), vec![user("member")], vec![user("member")]),
        (
            vec![user("owner"), user("viewer")],
            vec![user("owner"), user("member")],
            vec![user("member"), user("owner"), user("viewer")],
        ),
    ] {
        let harness = harness(current, false, HashSet::new());

        let delivery = harness
            .service
            .notify_users(vec![
                SoupRealtimePatch::for_entity(patch.clone()).with_named_recipients(named),
            ])
            .await
            .expect("patch is published");

        let mut recipients = harness
            .messages
            .lock()
            .expect("messages lock")
            .iter()
            .map(|message| {
                assert_eq!(message.patch, patch);
                message.user_id.clone()
            })
            .collect::<Vec<_>>();
        recipients.sort_by(|left, right| left.as_ref().cmp(right.as_ref()));
        assert_eq!(recipients, expected);
        assert_eq!(delivery.publish_count, expected.len());
    }
}

#[tokio::test]
async fn duplicate_accessors_are_deduplicated() {
    let one = user("one");
    let two = user("two");
    let harness = harness(vec![one.clone(), two, one], false, HashSet::new());

    harness
        .service
        .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
        .await
        .expect("patch is published");

    assert_eq!(harness.messages.lock().expect("messages lock").len(), 2);
}

#[tokio::test]
async fn access_failure_is_returned_and_prevents_publication() {
    let harness = harness(vec![user("one")], true, HashSet::new());

    let error = harness
        .service
        .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
        .await
        .expect_err("access failure reaches the caller");

    assert!(
        error
            .to_string()
            .contains("failed to expand current user access")
    );
    assert_eq!(harness.access_calls.load(Ordering::SeqCst), 1);
    assert!(harness.messages.lock().expect("messages lock").is_empty());
}

#[tokio::test]
async fn publisher_failure_is_returned_after_attempting_all_recipients() {
    let users = [user("one"), user("two"), user("three")];
    let harness = harness(
        users.to_vec(),
        false,
        HashSet::from([users[1].as_ref().to_string()]),
    );

    let error = harness
        .service
        .notify_users(vec![SoupRealtimePatch::for_entity(updated_document())])
        .await
        .expect_err("publication failure reaches the caller");

    assert!(
        error
            .to_string()
            .contains("1 realtime Soup publication(s) failed")
    );
    assert_eq!(harness.messages.lock().expect("messages lock").len(), 3);
}

#[tokio::test]
async fn a_batch_resolves_recipients_once_and_reaches_each_entitys_own_users() {
    let owner = user("owner");
    let guest = user("guest");
    let folder_document = document(DOCUMENT_ID);
    let shared_document = document(OTHER_DOCUMENT_ID);
    let unreachable_document = document("00000000-0000-0000-0000-000000000003");
    let calls = Arc::new(AtomicUsize::new(0));
    let messages = Arc::new(Mutex::new(Vec::new()));
    let service = SoupRealtimeServiceImpl::new(
        PerEntityAccessExpander {
            users_by_entity: HashMap::from([
                (folder_document.clone(), vec![owner.clone()]),
                (
                    shared_document.clone(),
                    vec![owner.clone(), guest.clone(), owner.clone()],
                ),
            ]),
            calls: calls.clone(),
        },
        FakePublisher {
            messages: messages.clone(),
            fail_users: HashSet::new(),
        },
    );

    let delivery = service
        .notify_users(vec![
            SoupRealtimePatch::for_entity(Patch::Deleted(folder_document.clone())),
            SoupRealtimePatch::for_entity(Patch::Deleted(shared_document.clone())),
            SoupRealtimePatch::for_entity(Patch::Deleted(unreachable_document)),
        ])
        .await
        .expect("batch is published");

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(delivery.publish_count, 3);
    assert_eq!(
        delivery.recipient_sets,
        HashSet::from([vec![owner.clone()], vec![guest.clone(), owner.clone()]])
    );
    let messages = messages.lock().expect("messages lock");
    let owner_patches = messages
        .iter()
        .filter(|message| message.user_id == owner)
        .map(|message| message.patch.clone())
        .collect::<Vec<_>>();
    assert_eq!(
        owner_patches,
        vec![
            Patch::Deleted(folder_document),
            Patch::Deleted(shared_document.clone())
        ]
    );
    let guest_patches = messages
        .iter()
        .filter(|message| message.user_id == guest)
        .map(|message| message.patch.clone())
        .collect::<Vec<_>>();
    assert_eq!(guest_patches, vec![Patch::Deleted(shared_document)]);
}
