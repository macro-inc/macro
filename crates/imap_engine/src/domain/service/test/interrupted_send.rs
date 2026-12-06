//! A send interrupted by a deploy: before its terminator it is replayed with
//! the same identity; after 250 its acceptance is committed first; a Sent copy
//! is attempted only when APPEND is the next command.
use super::fakes::AppendScript;
use super::*;
use crate::domain::inbound::ImapDrafts;
use std::sync::atomic::AtomicU32;

struct Fixture {
    repository: Arc<MemoryRepository>,
    transport: Arc<UncertainTransport>,
    body: Arc<ProviderWorkControl>,
    started: tokio::sync::mpsc::UnboundedReceiver<Uuid>,
    /// Signals the wait for the final reply, after the terminator left.
    final_reply: tokio::sync::mpsc::UnboundedReceiver<Uuid>,
    binding: Binding,
    draft: Draft,
}

const MESSAGE_ID: &str = "interrupted-send@example.net";

impl Fixture {
    async fn new() -> Self {
        Self::build(false).await
    }

    /// The peer never answers the terminator.
    async fn with_held_final_reply() -> Self {
        Self::build(true).await
    }

    async fn build(hold_final_reply: bool) -> Self {
        let repository = Arc::new(MemoryRepository {
            fingerprint_calls: Default::default(),
            fingerprint_failure: Default::default(),
            revision: Default::default(),
            scoped_acquire_errors: Default::default(),
            state: Default::default(),
            saved_unknown: AtomicBool::new(false),
            unreadable: Default::default(),
            largest_range: Default::default(),
            stale: Default::default(),
            fenced_health_saves: Default::default(),
            admissions: Default::default(),
            verification_failures: Default::default(),
            command_leases: None,
            owner_available: AtomicBool::new(true),
            owner_claims: AtomicU32::new(0),
            owner_gate: Default::default(),
            owner_errors: AtomicU32::new(0),
            renewal: Default::default(),
            releases: AtomicU32::new(0),
            acquire_gate: None,
            fail_projected_saves: Default::default(),
        });
        let (sender, started) = tokio::sync::mpsc::unbounded_channel();
        let body = Arc::new(ProviderWorkControl {
            idle: None,
            failures: Default::default(),
            organization: None,
            source: None,
            started: sender,
            released: tokio::sync::Semaphore::new(0),
        });
        let (final_sender, final_reply) = tokio::sync::mpsc::unbounded_channel();
        let held = hold_final_reply.then(|| {
            Arc::new(ProviderWorkControl {
                idle: None,
                failures: Default::default(),
                organization: None,
                source: None,
                started: final_sender,
                released: tokio::sync::Semaphore::new(0),
            })
        });
        let transport = Arc::new(UncertainTransport {
            repository: repository.clone(),
            submissions: AtomicU32::new(0),
            deadline: AtomicBool::new(false),
            sent_found: Default::default(),
            submission_deadline: Default::default(),
            submit_control: held,
            refusal: None,
            provider_work: None,
            terminators: Default::default(),
            accept: AtomicBool::new(true),
            body_control: Some(body.clone()),
            append: Default::default(),
        });
        let binding = Binding {
            link_id: Uuid::now_v7(),
            sync_generation: SyncGeneration::new(1),
            grant_generation: GrantGeneration::new(1),
        };
        let engine = Self::engine(&repository, &transport, CancellationToken::new());
        let draft = engine.create_draft(binding, OperationClass::Interactive, DraftInput {
                            correlation: Uuid::now_v7(),
                            revision: 1,
                            reply_to: None,
                            content: serde_json::json!({
                                "message_id": MESSAGE_ID,
                                "message": {
                                    "link_id": binding.link_id,
                                    "subject": "synthetic",
                                    "to": [{"email": "recipient@example.net", "name": null, "photo_url": null}],
                                    "body_text": "synthetic payload"
                                },
                                "from": {"email": "owner@example.net", "name": null, "photo_url": null},
                                "parent_message_id": null,
                                "references": null
                            }),
                        })
                .await
                .unwrap();
        Self {
            repository,
            transport,
            body,
            started,
            final_reply,
            binding,
            draft,
        }
    }

    /// A fresh engine process over the same database and SMTP peer.
    fn engine(
        repository: &Arc<MemoryRepository>,
        transport: &Arc<UncertainTransport>,
        shutdown: CancellationToken,
    ) -> Arc<Engine> {
        Arc::new(Engine::new_for_test(
            crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key")
                .unwrap(),
            repository.clone(),
            Arc::new(TestCipher),
            transport.clone(),
            tokio_util::task::TaskTracker::new(),
            shutdown,
        ))
    }

    /// An engine that gives an in-flight submission `drain` after shutdown.
    fn draining_engine(
        &self,
        shutdown: CancellationToken,
        drain: std::time::Duration,
    ) -> Arc<Engine> {
        Arc::new(
            Engine::new_for_test(
                crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key")
                    .unwrap(),
                self.repository.clone(),
                Arc::new(TestCipher),
                self.transport.clone(),
                tokio_util::task::TaskTracker::new(),
                shutdown,
            )
            .with_shutdown_drain(drain),
        )
    }

    fn submit(
        &self,
        engine: &Arc<Engine>,
    ) -> tokio::task::JoinHandle<Result<SubmissionOutcome, Error>> {
        let engine = engine.clone();
        let binding = self.binding;
        let id = self.draft.id.clone();
        // Untracked, so aborting the task stands in for the process dying.
        tokio::spawn(async move {
            engine
                .submit_untracked(binding, OperationClass::Interactive, &id)
                .await
        })
    }

    fn stored_draft(&self) -> DraftState {
        self.repository.state.lock().unwrap().drafts[&self.draft.id].clone()
    }

    fn frozen_message_id(&self) -> Option<String> {
        let draft = self.stored_draft();
        draft
            .frozen_content
            .as_ref()
            .unwrap_or(&draft.input.content)
            .get("message_id")
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    async fn account(&self) -> Account {
        self.repository.acquire(self.binding).await.unwrap()
    }
}

#[tokio::test]
async fn a_send_killed_before_its_terminator_is_replayed_once_with_the_same_message_id() {
    let mut fixture = Fixture::new().await;
    let first = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    let submission = fixture.submit(&first);
    // The body is on the wire without its terminator; the process dies.
    assert_eq!(fixture.started.recv().await, Some(fixture.binding.link_id));
    submission.abort();
    assert!(submission.await.unwrap_err().is_cancelled());
    let stranded = fixture.stored_draft();
    assert_eq!(stranded.submission, None);
    assert_eq!(fixture.frozen_message_id().as_deref(), Some(MESSAGE_ID));
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 0);

    // The replacement replays the same frozen submission.
    let replacement = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture.body.released.add_permits(1);
    let outcome: SubmissionOutcome = fixture.submit(&replacement).await.unwrap().unwrap();
    assert_eq!(outcome, SubmissionOutcome::Accepted);
    assert_eq!(fixture.transport.submissions.load(Ordering::Acquire), 2);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
    assert_eq!(fixture.frozen_message_id().as_deref(), Some(MESSAGE_ID));

    // Another replay returns the committed outcome without SMTP.
    let again: SubmissionOutcome = fixture.submit(&replacement).await.unwrap().unwrap();
    assert_eq!(again, SubmissionOutcome::Accepted);
    assert_eq!(fixture.transport.submissions.load(Ordering::Acquire), 2);
}

#[tokio::test]
async fn a_stopping_engine_abandons_the_terminator_and_another_instance_sends_it() {
    let mut fixture = Fixture::new().await;
    let shutdown = CancellationToken::new();
    let stopping = Fixture::engine(&fixture.repository, &fixture.transport, shutdown.clone());
    let submission = fixture.submit(&stopping);
    assert_eq!(fixture.started.recv().await, Some(fixture.binding.link_id));
    shutdown.cancel();
    fixture.body.released.add_permits(1);
    assert_eq!(submission.await.unwrap(), Err(Error::ShuttingDown));
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 0);
    assert_eq!(fixture.stored_draft().submission, None);

    let successor = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture.body.released.add_permits(1);
    let outcome: SubmissionOutcome = fixture.submit(&successor).await.unwrap().unwrap();
    assert_eq!(outcome, SubmissionOutcome::Accepted);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
}

#[tokio::test(start_paused = true)]
async fn a_body_still_sending_at_the_shutdown_drain_is_dropped_and_stays_replayable() {
    let mut fixture = Fixture::new().await;
    let shutdown = CancellationToken::new();
    let stopping = fixture.draining_engine(shutdown.clone(), std::time::Duration::from_secs(5));
    let submission = fixture.submit(&stopping);
    assert_eq!(fixture.started.recv().await, Some(fixture.binding.link_id));
    shutdown.cancel();
    // The peer never takes the rest of the body; the drain gives up on it.
    assert_eq!(submission.await.unwrap(), Err(Error::ShuttingDown));
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 0);
    assert_eq!(fixture.stored_draft().submission, None);

    let successor = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture.body.released.add_permits(1);
    let outcome: SubmissionOutcome = fixture.submit(&successor).await.unwrap().unwrap();
    assert_eq!(outcome, SubmissionOutcome::Accepted);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
}

#[tokio::test(start_paused = true)]
async fn a_final_reply_held_past_the_shutdown_drain_stays_unknown_and_is_never_resent() {
    let mut fixture = Fixture::with_held_final_reply().await;
    let shutdown = CancellationToken::new();
    let stopping = fixture.draining_engine(shutdown.clone(), std::time::Duration::from_secs(5));
    fixture.body.released.add_permits(1);
    let submission = fixture.submit(&stopping);
    // The terminator left; the peer holds its reply as shutdown starts.
    assert_eq!(
        fixture.final_reply.recv().await,
        Some(fixture.binding.link_id)
    );
    shutdown.cancel();
    assert_eq!(submission.await.unwrap(), Ok(SubmissionOutcome::Unknown));
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
    assert_eq!(
        fixture.stored_draft().submission,
        Some(SubmissionOutcome::Unknown)
    );

    // A successor never sends the stored Unknown again.
    let successor = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    let _ = fixture.submit(&successor).await.unwrap();
    assert_eq!(fixture.transport.submissions.load(Ordering::Acquire), 1);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
}

#[tokio::test]
async fn a_send_killed_after_250_keeps_its_acceptance_and_replays_the_projection() {
    let fixture = Fixture::new().await;
    let engine = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture.body.released.add_permits(1);
    // The fake transport asserts that acceptance is stored, alone, before it
    // returns; here the projection is then lost with the process.
    let outcome: SubmissionOutcome = fixture.submit(&engine).await.unwrap().unwrap();
    assert_eq!(outcome, SubmissionOutcome::Accepted);
    {
        let mut state = fixture.repository.state.lock().unwrap();
        state.messages.remove(&fixture.draft.id);
        state
            .drafts
            .get_mut(&fixture.draft.id)
            .unwrap()
            .sent_projection_pending = true;
    }
    *fixture.transport.append.lock().unwrap() = AppendScript::Stored;

    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let state = fixture.repository.state.lock().unwrap();
    let message = &state.messages[&fixture.draft.id];
    assert!(message.is_sent);
    let draft = &state.drafts[&fixture.draft.id];
    assert_eq!(draft.submission, Some(SubmissionOutcome::Accepted));
    assert!(!draft.sent_projection_pending);
    assert!(!draft.sent_copy_pending);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
}

#[tokio::test]
async fn a_final_save_failing_after_250_keeps_the_acceptance_and_its_sent_copy_owed() {
    let fixture = Fixture::new().await;
    let engine = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture
        .repository
        .fail_projected_saves
        .store(true, Ordering::Release);
    fixture.body.released.add_permits(1);
    let outcome: SubmissionOutcome = fixture.submit(&engine).await.unwrap().unwrap();
    assert_eq!(outcome, SubmissionOutcome::Accepted);
    let draft = fixture.stored_draft();
    assert_eq!(draft.submission, Some(SubmissionOutcome::Accepted));
    assert!(
        draft.sent_copy_pending,
        "a server that keeps no Sent copy still gets one"
    );
    assert!(draft.sent_projection_pending);

    // The next post-send round projects the message and APPENDs its copy.
    fixture
        .repository
        .fail_projected_saves
        .store(false, Ordering::Release);
    *fixture.transport.append.lock().unwrap() = AppendScript::Stored;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let state = fixture.repository.state.lock().unwrap();
    assert!(state.messages[&fixture.draft.id].is_sent);
    let draft = &state.drafts[&fixture.draft.id];
    assert!(!draft.sent_copy_pending);
    assert!(!draft.sent_projection_pending);
    assert_eq!(fixture.transport.terminators.load(Ordering::Acquire), 1);
}

async fn accepted_send_with_copy_pending(append: AppendScript) -> (Fixture, Arc<Engine>) {
    let fixture = Fixture::new().await;
    let engine = Fixture::engine(
        &fixture.repository,
        &fixture.transport,
        CancellationToken::new(),
    );
    fixture.body.released.add_permits(1);
    fixture.submit(&engine).await.unwrap().unwrap();
    assert!(fixture.stored_draft().sent_copy_pending);
    *fixture.transport.append.lock().unwrap() = append;
    (fixture, engine)
}

#[tokio::test]
async fn a_sent_copy_that_fails_before_append_is_attempted_again() {
    let (fixture, engine) = accepted_send_with_copy_pending(AppendScript::FailBeforeGate).await;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let draft = fixture.stored_draft();
    assert!(draft.sent_copy_pending);
    assert!(!draft.sent_copy_attempted);

    *fixture.transport.append.lock().unwrap() = AppendScript::Stored;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let draft = fixture.stored_draft();
    assert!(!draft.sent_copy_pending);
    assert!(
        fixture
            .transport
            .sent_found
            .lock()
            .unwrap()
            .contains(MESSAGE_ID)
    );
}

#[tokio::test]
async fn a_refused_append_is_retried_and_an_uncertain_one_only_searched() {
    let (fixture, engine) = accepted_send_with_copy_pending(AppendScript::Refused).await;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let draft = fixture.stored_draft();
    assert!(draft.sent_copy_pending);
    assert!(!draft.sent_copy_attempted);

    // The retried APPEND loses its connection: the copy is unresolved.
    *fixture.transport.append.lock().unwrap() = AppendScript::Uncertain;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    assert!(fixture.stored_draft().sent_copy_attempted);
    let appends = fixture.transport.submissions.load(Ordering::Acquire);

    // Recovery only searches; it never APPENDs a second copy.
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    assert_eq!(
        fixture.transport.submissions.load(Ordering::Acquire),
        appends
    );
    let draft = fixture.stored_draft();
    assert!(draft.sent_copy_pending);
    assert!(draft.sent_copy_attempted);
}

#[tokio::test]
async fn an_append_never_written_clears_its_gate_and_is_attempted_again() {
    let (fixture, engine) = accepted_send_with_copy_pending(AppendScript::NotSent).await;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let draft = fixture.stored_draft();
    assert!(draft.sent_copy_pending);
    assert!(!draft.sent_copy_attempted);

    *fixture.transport.append.lock().unwrap() = AppendScript::Stored;
    let mut account = fixture.account().await;
    engine.reconcile_sent(&mut account).await.unwrap();
    let draft = fixture.stored_draft();
    assert!(!draft.sent_copy_pending);
    assert!(!draft.sent_copy_attempted);
}
