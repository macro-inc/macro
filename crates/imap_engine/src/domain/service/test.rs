use super::*;
use crate::domain::inbound::{ImapDrafts, ImapMailbox};
use chrono::TimeZone;
use std::sync::atomic::{AtomicBool, Ordering};

mod admission;
mod credential_health;
pub(crate) mod fake_server;
mod fakes;
mod fingerprint;
pub(crate) mod folder_sync;
mod idle;
mod interrupted_send;
mod ownership;
mod reads;
pub(crate) mod send_lifetime;
pub(crate) mod sync_cost;
mod verification_admission;
pub(crate) use fakes::{
    MemoryRepository, ProviderWorkControl, RecordingNotifier, TestCipher, UncertainTransport,
};

#[tokio::test]
async fn equal_message_id_with_different_content_never_deduplicates_or_crosses_accounts() {
    let mut states = Vec::new();
    for body in ["One", "Two"] {
        let server = sync_cost::inbox(0);
        server.with(|s| {
            let mut message = fake_server::FakeMessage::numbered(1);
            message.header =
                format!("Message-ID: <same@attacker.example>\r\nSubject: {body}\r\n\r\n")
                    .into_bytes();
            s.append("INBOX", message);
        });
        let f = sync_cost::fixture(server);
        f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
        states.push(f.repository.state.lock().unwrap().clone());
    }
    let (first, second) = (&states[0], &states[1]);
    assert_ne!(first.messages.keys().next(), second.messages.keys().next());
    assert_ne!(
        first.messages.values().next().unwrap().thread_id,
        second.messages.values().next().unwrap().thread_id
    );
}

#[test]
fn initial_pages_use_keyset_and_later_changes_remain_visible() {
    let mut state = AccountState::default();
    let mut folder = FolderState::new(
        Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: None,
        },
        "INBOX".into(),
    );
    folder.uid_validity = UidValidity::new(10);
    folder.sequence = 501;
    for n in 0..501 {
        let id = format!("m:{n:04}");
        state.locations.push(Location::new(
            "inbox".into(),
            UidValidity::new(10).unwrap(),
            Uid::new(n + 1).unwrap(),
            MessageId::from(id.as_str()),
            MessageFingerprint::new(
                id.as_bytes(),
                chrono::DateTime::from_timestamp(0, 0).unwrap(),
                0,
            ),
        ));
        folder.journal.push(Change {
            sequence: u64::from(n) + 1,
            id: MessageId::from(id.as_str()),
            removed: false,
        });
    }
    state.folders.insert("inbox".into(), folder);
    let first = changes(&state, &FolderId::from("inbox"), None).unwrap();
    assert!(first.has_more);
    assert_eq!(first.changed.len(), 500);
    state.locations.retain(|l| l.message_id != "m:0001");
    state.locations.push(Location::new(
        "inbox".into(),
        UidValidity::new(10).unwrap(),
        Uid::new(999).unwrap(),
        "m:0000a".into(),
        MessageFingerprint::new(b"new", chrono::DateTime::from_timestamp(0, 0).unwrap(), 0),
    ));
    let folder = state.folders.get_mut("inbox").unwrap();
    folder.sequence = 502;
    folder.journal.push(Change {
        sequence: 502,
        id: "m:0000a".into(),
        removed: false,
    });
    let second = changes(&state, &FolderId::from("inbox"), Some(&first.position)).unwrap();
    assert_eq!(second.changed, vec!["m:0500"]);
    assert!(!second.has_more);
    let delta = changes(&state, &FolderId::from("inbox"), Some(&second.position)).unwrap();
    assert_eq!(delta.changed, vec!["m:0000a"]);
}

#[tokio::test]
async fn uncertain_send_is_persisted_before_io_and_is_not_sent_again_after_restart() {
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: std::sync::Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(true),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let transport = Arc::new(UncertainTransport {
        repository: repository.clone(),
        submissions: std::sync::atomic::AtomicU32::new(0),
        deadline: AtomicBool::new(false),
        sent_found: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        submission_deadline: std::sync::Mutex::new(None),
        submit_control: None,
        refusal: None,
        provider_work: None,
        terminators: Default::default(),
        accept: Default::default(),
        body_control: None,
        append: Default::default(),
    });
    let binding = Binding {
        link_id: Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let correlation = Uuid::now_v7();
    let input = DraftInput {
        correlation,
        revision: 1,
        reply_to: None,
        content: serde_json::json!(
        {
            "message_id": "send-once@example.net",
            "message": {
                "link_id": binding.link_id,
                "subject": "test",
                "to": [
                    {
                        "email": "recipient@example.net",
                        "name": null,
                        "photo_url": null
                    }
                ],
                "body_text": "payload"
            },
            "from": {
                "email": "owner@example.net",
                "name": null,
                "photo_url": null
            },
            "parent_message_id": null,
            "references": null
        }
        ),
    };
    let created: Draft = engine
        .create_draft(binding, OperationClass::Interactive, input)
        .await
        .unwrap();
    let first: SubmissionOutcome = engine
        .submit_untracked(binding, OperationClass::Interactive, &created.id)
        .await
        .unwrap();
    assert_eq!(first, SubmissionOutcome::Unknown);
    let restarted = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository,
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let second: SubmissionOutcome = restarted
        .submit_untracked(binding, OperationClass::Interactive, &created.id)
        .await
        .unwrap();
    assert_eq!(second, SubmissionOutcome::Unknown);
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
    {
        let mut state = transport.repository.state.lock().unwrap();
        let mut unrelated = state.drafts[&created.id].clone();
        unrelated.draft.id = "a-unprovable".into();
        let mut send: SendRequest =
            serde_json::from_value(unrelated.frozen_content.take().unwrap()).unwrap();
        send.message_id = Some("unprovable@example.com".into());
        unrelated.frozen_content = Some(serde_json::to_value(send).unwrap());
        state.drafts.insert("a-unprovable".into(), unrelated);
    }
    let pending: Option<Draft> = restarted
        .draft(binding, OperationClass::Interactive, &created.id)
        .await
        .unwrap();
    assert!(pending.unwrap().is_draft);
    transport
        .sent_found
        .lock()
        .unwrap()
        .insert("send-once@example.net".into());
    let confirmed: Option<Draft> = restarted
        .draft(binding, OperationClass::Interactive, &created.id)
        .await
        .unwrap();
    assert!(!confirmed.unwrap().is_draft);
    assert_eq!(
        transport.repository.state.lock().unwrap().drafts["a-unprovable"].submission,
        Some(SubmissionOutcome::Unknown)
    );
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
}

#[tokio::test]
async fn a_send_deadline_pauses_other_attempts_but_never_replays_the_unknown_one() {
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: std::sync::Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(true),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let transport = Arc::new(UncertainTransport {
        repository: repository.clone(),
        submissions: std::sync::atomic::AtomicU32::new(0),
        deadline: AtomicBool::new(true),
        sent_found: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        submission_deadline: std::sync::Mutex::new(None),
        submit_control: None,
        refusal: None,
        provider_work: None,
        terminators: Default::default(),
        accept: Default::default(),
        body_control: None,
        append: Default::default(),
    });
    let binding = Binding {
        link_id: Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let first = Uuid::now_v7();
    let second = Uuid::now_v7();
    for correlation in [first, second] {
        let input = DraftInput {
            correlation,
            revision: 1,
            reply_to: None,
            content: serde_json::json!(
            {
                "message_id": format!("{correlation}@example.net"),
                "message": {
                    "link_id": binding.link_id,
                    "subject": "deadline",
                    "to": [
                        {
                            "email": "recipient@example.net",
                            "name": null,
                            "photo_url": null
                        }
                    ],
                    "body_text": "payload"
                },
                "from": {
                    "email": "owner@example.net",
                    "name": null,
                    "photo_url": null
                },
                "parent_message_id": null,
                "references": null
            }
            ),
        };
        engine
            .create_draft(binding, OperationClass::Interactive, input)
            .await
            .unwrap();
    }
    let first_id = format!("m:{first}");
    assert_eq!(
        engine
            .submit_untracked(
                binding,
                OperationClass::Interactive,
                &MessageId::from(first_id.as_str())
            )
            .await
            .unwrap(),
        SubmissionOutcome::Unknown
    );
    let until = repository.state.lock().unwrap().send_penalty_until.unwrap();
    assert!(until > Utc::now() + Duration::minutes(9));
    assert_eq!(
        engine
            .submit_untracked(
                binding,
                OperationClass::Interactive,
                &MessageId::from(format!("m:{second}").as_str())
            )
            .await
            .unwrap_err(),
        Error::ConnectionUnavailable
    );
    assert_eq!(
        engine
            .submit_untracked(
                binding,
                OperationClass::Interactive,
                &MessageId::from(first_id.as_str())
            )
            .await
            .unwrap(),
        SubmissionOutcome::Unknown
    );
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
}

mod gmail;

#[tokio::test]
async fn ambiguous_sent_append_is_fenced_across_restart_even_with_blind_search_and_many_later_messages()
 {
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: std::sync::Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(true),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let transport = Arc::new(UncertainTransport {
        repository: repository.clone(),
        submissions: std::sync::atomic::AtomicU32::new(0),
        deadline: AtomicBool::new(false),
        sent_found: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        submission_deadline: std::sync::Mutex::new(None),
        submit_control: None,
        refusal: None,
        provider_work: None,
        terminators: Default::default(),
        accept: Default::default(),
        body_control: None,
        append: Default::default(),
    });
    let binding = Binding {
        link_id: Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let id = "sent-once".to_owned();
    let correlation = Uuid::now_v7();
    let input = DraftInput {
        correlation,
        revision: 1,
        reply_to: None,
        content: serde_json::json!(
        {
            "message_id": "sent-once@example.net",
            "message": {
                "link_id": binding.link_id,
                "subject": "test",
                "to": [
                    {
                        "email": "recipient@example.net",
                        "name": null,
                        "photo_url": null
                    }
                ],
                "body_text": "readable fallback"
            },
            "from": {
                "email": "owner@example.net",
                "name": null,
                "photo_url": null
            },
            "parent_message_id": null,
            "references": null
        }
        ),
    };
    let mut draft = new_draft(
        &AccountState::default(),
        MessageId::from(id.as_str()),
        input,
    )
    .unwrap();
    draft.submission = Some(SubmissionOutcome::Accepted);
    draft.sent_copy_pending = true;
    draft.draft.is_draft = false;
    let send: SendRequest = serde_json::from_value(draft.input.content.clone()).unwrap();
    draft.frozen_content = Some(serde_json::to_value(&send).unwrap());
    let mime = send.build_mime().unwrap();
    let fallback = Message {
        id: MessageId::from(id.as_str()),
        thread_id: "thread".into(),
        folder_id: "virtual:sent".into(),
        flags: vec!["\\Seen".into()],
        tags: vec![],
        version: "sent".into(),
        mime_base64: STANDARD.encode(&mime),
        source_complete: true,
        size: mime.len() as u32,
        received_at: Utc::now(),
        is_sent: true,
        draft_correlation: Some(correlation),
        classification: None,
    };
    {
        let mut state = repository.state.lock().unwrap();
        state.drafts.insert(MessageId::from(id.as_str()), draft);
        state
            .messages
            .insert(MessageId::from(id.as_str()), fallback.clone());
    }
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let mut account = repository.acquire(binding).await.unwrap();
    engine.reconcile_sent(&mut account).await.unwrap();
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
    assert!(account.state.drafts[&id].sent_copy_pending);
    // Simulate a server whose Message-ID SEARCH is blind and whose recent UID window is displaced.
    {
        let mut state = repository.state.lock().unwrap();
        for index in 0..250 {
            let mut later = fallback.clone();
            later.id = MessageId::from(format!("later-{index}").as_str());
            state.messages.insert(later.id.clone(), later);
        }
    }
    let restarted = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let mut account = repository.acquire(binding).await.unwrap();
    restarted.reconcile_sent(&mut account).await.unwrap();
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
    assert!(account.state.drafts[&id].sent_copy_attempted);
    assert!(account.state.drafts[&id].sent_copy_pending);
    transport
        .sent_found
        .lock()
        .unwrap()
        .insert("sent-once@example.net".into());
    restarted.reconcile_sent(&mut account).await.unwrap();
    assert!(!account.state.drafts[&id].sent_copy_pending);
    assert!(account.state.drafts[&id].frozen_content.is_none());
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
    let readable: Option<Message> = restarted
        .message(
            binding,
            OperationClass::Interactive,
            &MessageId::from(id.as_str()),
        )
        .await
        .unwrap();
    assert!(readable.unwrap().source_complete);
}

#[tokio::test]
async fn an_actor_that_loses_its_first_owner_claim_exits_instead_of_holding_capacity() {
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: std::sync::Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(false),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let transport = Arc::new(UncertainTransport {
        repository: repository.clone(),
        submissions: std::sync::atomic::AtomicU32::new(0),
        deadline: AtomicBool::new(false),
        sent_found: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        submission_deadline: std::sync::Mutex::new(None),
        submit_control: None,
        refusal: None,
        provider_work: None,
        terminators: Default::default(),
        accept: Default::default(),
        body_control: None,
        append: Default::default(),
    });
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository,
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let binding = Binding {
        link_id: Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        engine.run_account(binding, tokio_util::sync::CancellationToken::new()),
    )
    .await
    .expect("a replica loser must release its local slot immediately");
    assert!(result.is_ok());
    assert_eq!(transport.submissions.load(Ordering::Acquire), 0);
}

#[tokio::test]
async fn a_definite_refusal_clears_the_unknown_fence_without_persisting_new_outcome_vocabulary() {
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: std::sync::Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(true),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let transport = Arc::new(UncertainTransport {
        repository: repository.clone(),
        submissions: std::sync::atomic::AtomicU32::new(0),
        deadline: AtomicBool::new(false),
        sent_found: std::sync::Mutex::new(std::collections::BTreeSet::new()),
        submission_deadline: std::sync::Mutex::new(None),
        submit_control: None,
        refusal: Some(SubmissionRefusal {
            phase: SubmissionRefusalPhase::Recipient,
            recipient_index: Some(0),
            reply_class: Some(SubmissionRefusalClass::Permanent),
        }),
        provider_work: None,
        terminators: Default::default(),
        accept: Default::default(),
        body_control: None,
        append: Default::default(),
    });
    let binding = Binding {
        link_id: Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        transport.clone(),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let correlation = Uuid::now_v7();
    let input = DraftInput {
        correlation,
        revision: 1,
        reply_to: None,
        content: serde_json::json!(
        {
            "message_id": "send-once@example.net",
            "message": {
                "link_id": binding.link_id,
                "subject": "test",
                "to": [
                    {
                        "email": "recipient@example.net",
                        "name": null,
                        "photo_url": null
                    }
                ],
                "body_text": "payload"
            },
            "from": {
                "email": "owner@example.net",
                "name": null,
                "photo_url": null
            },
            "parent_message_id": null,
            "references": null
        }
        ),
    };
    let created: Draft = engine
        .create_draft(binding, OperationClass::Interactive, input)
        .await
        .unwrap();

    let outcome: SubmissionOutcome = engine
        .submit_untracked(binding, OperationClass::Interactive, &created.id)
        .await
        .unwrap();
    assert!(matches!(
        outcome,
        SubmissionOutcome::Rejected {
            refusal: SubmissionRefusal {
                phase: SubmissionRefusalPhase::Recipient,
                recipient_index: Some(0),
                ..
            }
        }
    ));
    let state = repository.state.lock().unwrap();
    assert_eq!(state.drafts[&created.id].submission, None);
    assert!(state.drafts[&created.id].frozen_content.is_some());
    // A refusal comes before the terminator fence: Unknown is never saved.
    assert!(!repository.saved_unknown.load(Ordering::Acquire));
    assert_eq!(transport.submissions.load(Ordering::Acquire), 1);
}
