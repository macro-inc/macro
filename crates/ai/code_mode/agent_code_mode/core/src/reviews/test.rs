use super::*;
use crate::{ExecutionRecord, ExecutionStatus};
use macro_user_id::cowlike::CowLike;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

#[derive(Default)]
struct Store(
    Mutex<HashMap<(AgentSessionId, Uuid), ReviewRecord>>,
    tokio::sync::Notify,
    Mutex<Vec<PendingNotification>>,
);
#[async_trait]
impl ReviewStore for Store {
    async fn create(
        &self,
        record: &ReviewRecord,
        max_per_session: u16,
    ) -> Result<(), CodeModeError> {
        let mut rows = self.0.lock().unwrap();
        if rows
            .values()
            .filter(|row| row.session_id == record.session_id)
            .count()
            >= usize::from(max_per_session)
        {
            return Err(invalid());
        }
        rows.insert((record.session_id, record.id.0), record.clone());
        Ok(())
    }
    async fn get(
        &self,
        session: AgentSessionId,
        id: ReviewId,
    ) -> Result<ReviewRecord, CodeModeError> {
        self.0
            .lock()
            .unwrap()
            .get(&(session, id.0))
            .cloned()
            .ok_or(CodeModeError::NotFound)
    }
    async fn list(
        &self,
        session: AgentSessionId,
        execution: ExecutionId,
    ) -> Result<Vec<ReviewRecord>, CodeModeError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .values()
            .filter(|row| row.session_id == session && row.execution_id == Some(execution))
            .cloned()
            .collect())
    }
    async fn save(
        &self,
        expected: i64,
        record: &ReviewRecord,
        notification: Option<&PendingNotification>,
    ) -> Result<(), CodeModeError> {
        let mut rows = self.0.lock().unwrap();
        let current = rows
            .get_mut(&(record.session_id, record.id.0))
            .ok_or(CodeModeError::NotFound)?;
        if current.revision != expected {
            return Err(CodeModeError::Conflict);
        }
        *current = record.clone();
        if let Some(notification) = notification {
            self.2.lock().unwrap().push(notification.clone());
        }
        self.1.notify_waiters();
        Ok(())
    }
}
struct Executions {
    session: AgentSessionId,
    execution: ExecutionId,
}
#[async_trait]
impl ExecutionStore for Executions {
    async fn create(&self, _: AgentSessionId, _: &ExecutionRecord) -> Result<(), CodeModeError> {
        unreachable!()
    }
    async fn save(&self, _: AgentSessionId, _: &ExecutionRecord) -> Result<(), CodeModeError> {
        unreachable!()
    }
    async fn get(
        &self,
        session: AgentSessionId,
        execution: ExecutionId,
    ) -> Result<ExecutionRecord, CodeModeError> {
        if session != self.session || execution != self.execution {
            return Err(CodeModeError::NotFound);
        }
        Ok(ExecutionRecord {
            acting_as: None,
            turn_id: None,
            execution_id: execution,
            source: String::new(),
            status: ExecutionStatus::Running,
            result: None,
            error: None,
            calls: vec![],
            activity: Vec::new(),
            activity_truncated: false,
            module: None,
            permission: None,
        })
    }
}
struct Actions {
    owner: MacroUserIdStr<'static>,
    archived: AtomicBool,
    prompter: Mutex<Option<TurnPrompter>>,
    active_turn: Mutex<Option<agent_runtime_protocol_core::action::AgentActionId>>,
    calls: Mutex<Vec<String>>,
    actors: Mutex<Vec<String>>,
    presentations: Mutex<Vec<ReviewId>>,
    announcements: Mutex<Vec<(ReviewId, i64)>>,
    announced: tokio::sync::Notify,
    views: Mutex<Vec<(AgentSessionId, PresentedView)>>,
    fail_presentation: AtomicBool,
    block_actions: AtomicBool,
    action_gate: tokio::sync::Notify,
    action_started: tokio::sync::Notify,
    approvable: AtomicBool,
    fail_import: AtomicBool,
    /// The import's write fence refuses the approved plan.
    refuse_import: AtomicBool,
    /// Reviews let go of when dismissed.
    released: Mutex<Vec<ReviewId>>,
    /// Why a new review cannot be presented, when it cannot.
    refuse_presentation: Mutex<Option<String>>,
    /// Why a saved review can never be presented, found while presenting it.
    unpresentable: Mutex<Option<String>>,
    dependency: Mutex<Option<Uuid>>,
    /// Whom each CRM deletion was counted as.
    counted_as: Mutex<Vec<String>>,
    /// Why counting a CRM deletion is refused, when it is.
    refuse_counting: Mutex<Option<String>>,
    /// Deletions still to find their records changed since the count.
    stale_deletions: AtomicUsize,
    /// Deletions still to go unanswered.
    unanswered_deletions: AtomicUsize,
}
fn deletion_preview(revision: &str) -> CrmDeletionPreview {
    CrmDeletionPreview {
        companies: 1,
        contacts: 2,
        pipelines: 1,
        discussions: 0,
        domains: vec!["acme.example".into()],
        synced_companies: 1,
        revision: revision.into(),
    }
}
fn crm_deletion(item: &ReviewRecord) -> &ReviewItem<CrmDeletionDraft, CrmDeletionResult> {
    let ReviewItems::CrmDeletion(items) = &item.items else {
        panic!("not a CRM deletion review");
    };
    &items[0]
}
impl Actions {
    async fn act(&self, account_holder: &MacroUserIdStr<'static>, call: String) {
        self.actors.lock().unwrap().push(account_holder.to_string());
        self.calls.lock().unwrap().push(call);
        self.action_started.notify_one();
        if self.block_actions.load(Ordering::SeqCst) {
            self.action_gate.notified().await;
        }
    }
}
#[async_trait]
impl ReviewActions for Actions {
    async fn normalize(&self, record: &mut ReviewRecord) -> Result<bool, CodeModeError> {
        let Some(dependency) = *self.dependency.lock().unwrap() else {
            return Ok(false);
        };
        if let ReviewItems::Import(items) = &mut record.items {
            if !items[0].draft.excluded.contains(&dependency) {
                items[0].draft.excluded.push(dependency);
                return Ok(true);
            }
        }
        Ok(false)
    }

    async fn session(&self, _: AgentSessionId) -> Result<ReviewSession, CodeModeError> {
        Ok(ReviewSession {
            owner: self.owner.clone(),
            archived: self.archived.load(Ordering::SeqCst),
            prompter: self.prompter.lock().unwrap().clone(),
            active_turn: *self.active_turn.lock().unwrap(),
        })
    }
    async fn approvable(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<bool, CodeModeError> {
        assert_eq!(account_holder, &record.acting_user);
        Ok(self.approvable.load(Ordering::SeqCst))
    }
    async fn released(
        &self,
        owner: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        assert_eq!(owner, &self.owner);
        self.released.lock().unwrap().push(record.id);
        Ok(())
    }
    async fn presentable(
        &self,
        owner: &MacroUserIdStr<'static>,
        _: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        assert_eq!(owner, &self.owner);
        match self.refuse_presentation.lock().unwrap().clone() {
            Some(reason) => Err(CodeModeError::Invalid(reason)),
            None => Ok(()),
        }
    }
    async fn send_email(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        draft: &EmailDraft,
    ) -> Result<EmailResult, CodeModeError> {
        self.act(account_holder, draft.subject.clone()).await;
        if draft.subject == "fail" {
            return Err(invalid());
        }
        Ok(EmailResult::Sent {
            message_id: macro_uuid::generate_uuid_v7(),
            thread_id: macro_uuid::generate_uuid_v7(),
        })
    }
    async fn create_calendar_event(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &CalendarDraft,
    ) -> Result<CalendarResult, CodeModeError> {
        unreachable!("these tests present email and import reviews")
    }
    async fn prepare(&self, record: &mut ReviewRecord) -> Result<(), CodeModeError> {
        let ReviewItems::CrmDeletion(items) = &mut record.items else {
            return Ok(());
        };
        self.counted_as
            .lock()
            .unwrap()
            .push(record.acting_user.to_string());
        if let Some(reason) = self.refuse_counting.lock().unwrap().clone() {
            return Err(CodeModeError::Invalid(reason));
        }
        items[0].draft = items[0].draft.counted(deletion_preview("r1"));
        Ok(())
    }
    async fn delete_crm_records(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        _: &ReviewRecord,
        draft: &CrmDeletionDraft,
    ) -> Result<CrmDeletionAttempt, CodeModeError> {
        self.act(account_holder, "delete".into()).await;
        if self
            .stale_deletions
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return Ok(CrmDeletionAttempt::Changed(Box::new(
                draft.counted(deletion_preview("r2")),
            )));
        }
        if self
            .unanswered_deletions
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return Ok(CrmDeletionAttempt::Unconfirmed);
        }
        Ok(CrmDeletionAttempt::Deleted(CrmDeletionResult {
            removal_id: macro_uuid::generate_uuid_v7(),
            companies: vec![macro_uuid::generate_uuid_v7()],
            contacts: vec![macro_uuid::generate_uuid_v7(); 2],
            blocked_domains: if draft.blocks_domains() {
                vec!["acme.example".into()]
            } else {
                vec![]
            },
        }))
    }
    async fn start_import(
        &self,
        account_holder: &MacroUserIdStr<'static>,
        _: &ReviewRecord,
        _: &ImportDraft,
    ) -> Result<ImportResult, CodeModeError> {
        self.act(account_holder, "import".into()).await;
        if self.refuse_import.load(Ordering::SeqCst) {
            return Err(CodeModeError::NotApprovable(
                "The import was not started: the import plan failed.".into(),
            ));
        }
        if self.fail_import.load(Ordering::SeqCst) {
            return Err(invalid());
        }
        Ok(ImportResult::default())
    }
    async fn present(
        &self,
        owner: &MacroUserIdStr<'static>,
        record: &ReviewRecord,
    ) -> Result<(), CodeModeError> {
        assert_eq!(owner, &self.owner);
        self.presentations.lock().unwrap().push(record.id);
        if let Some(reason) = self.unpresentable.lock().unwrap().clone() {
            return Err(CodeModeError::Unpresentable(reason));
        }
        if self.fail_presentation.load(Ordering::SeqCst) {
            return Err(invalid());
        }
        Ok(())
    }
    async fn announce_update(&self, record: &ReviewRecord) -> Result<(), CodeModeError> {
        self.announcements
            .lock()
            .unwrap()
            .push((record.id, record.revision));
        self.announced.notify_waiters();
        Ok(())
    }
    async fn present_view(
        &self,
        owner: &MacroUserIdStr<'static>,
        session: AgentSessionId,
        view: &PresentedView,
    ) -> Result<(), CodeModeError> {
        assert_eq!(owner, &self.owner);
        self.views.lock().unwrap().push((session, view.clone()));
        Ok(())
    }
}
struct Fixture {
    service: ReviewService,
    store: Arc<Store>,
    actions: Arc<Actions>,
    session: AgentSessionId,
    execution: ExecutionId,
}
impl Fixture {
    fn new() -> Self {
        let session = AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7());
        let execution = ExecutionId::mint();
        let owner = MacroUserIdStr::parse_from_str("macro|reviews@macro.local")
            .unwrap()
            .into_owned();
        let store = Arc::new(Store::default());
        let actions = Arc::new(Actions {
            owner,
            archived: AtomicBool::new(false),
            prompter: Mutex::new(None),
            active_turn: Mutex::new(None),
            calls: Mutex::default(),
            actors: Mutex::default(),
            presentations: Mutex::default(),
            announcements: Mutex::default(),
            announced: tokio::sync::Notify::new(),
            views: Mutex::default(),
            fail_presentation: AtomicBool::new(false),
            block_actions: AtomicBool::new(false),
            action_gate: tokio::sync::Notify::new(),
            action_started: tokio::sync::Notify::new(),
            approvable: AtomicBool::new(true),
            fail_import: AtomicBool::new(false),
            refuse_import: AtomicBool::new(false),
            released: Mutex::new(Vec::new()),
            refuse_presentation: Mutex::new(None),
            unpresentable: Mutex::new(None),
            dependency: Mutex::new(None),
            counted_as: Mutex::default(),
            refuse_counting: Mutex::new(None),
            stale_deletions: AtomicUsize::new(0),
            unanswered_deletions: AtomicUsize::new(0),
        });
        let service = ReviewService::new(
            store.clone(),
            Arc::new(Executions { session, execution }),
            actions.clone(),
        );
        Self {
            service,
            store,
            actions,
            session,
            execution,
        }
    }
    fn edit(&self) -> EntityAccessReceipt<EditAccessLevel> {
        EntityAccessReceipt::dangerously_assert_authenticated_user(
            self.actions.owner.clone(),
            &self.session.to_string(),
            EntityType::AgentSession,
        )
    }
    fn view(&self) -> EntityAccessReceipt<ViewAccessLevel> {
        EntityAccessReceipt::dangerously_assert_authenticated_user(
            self.actions.owner.clone(),
            &self.session.to_string(),
            EntityType::AgentSession,
        )
    }
    fn input(&self, kind: &str, drafts: Vec<Value>) -> CreateReview {
        let input = json!({
            "executionId": self.execution,
            "title": "Drafts",
            "kind": kind,
            "drafts": drafts,
        });
        decode(&serde_json::to_vec(&input).unwrap()).unwrap()
    }
    async fn create(&self, drafts: Vec<Value>) -> ReviewRecord {
        self.service
            .create(
                &self.edit(),
                &self.actions.owner,
                self.input("email", drafts),
            )
            .await
            .unwrap()
    }
    async fn settled(&self, id: ReviewId) -> ReviewRecord {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let changed = self.store.1.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                let row = self.store.get(self.session, id).await.unwrap();
                if row
                    .items
                    .states()
                    .iter()
                    .all(|item| item.status != ReviewItemStatus::Submitting)
                {
                    return row;
                }
                changed.await;
            }
        })
        .await
        .expect("review task completed")
    }
}
/// A review records the turn running when it was created, read from the
/// session rather than the caller, and none when no turn is running; the
/// record keeps it out of what it shows the app.
#[tokio::test]
async fn a_review_records_the_turn_running_when_it_was_created() {
    let f = Fixture::new();
    let draft = json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]});
    assert_eq!(f.create(vec![draft.clone()]).await.turn_id, None);
    let turn = agent_runtime_protocol_core::action::AgentActionId::mint();
    *f.actions.active_turn.lock().unwrap() = Some(turn);
    let record = f.create(vec![draft]).await;
    assert_eq!(record.turn_id, Some(turn.as_uuid()));
    let stored = f.store.get(f.session, record.id).await.unwrap();
    assert_eq!(stored.turn_id, Some(turn.as_uuid()));
}

#[tokio::test]
async fn owner_receipt_execution_and_archive_are_enforced_before_creation() {
    let f = Fixture::new();
    let stranger = MacroUserIdStr::parse_from_str("macro|other@macro.local")
        .unwrap()
        .into_owned();
    assert!(matches!(
        f.service
            .create(
                &f.edit(),
                &stranger,
                f.input(
                    "email",
                    vec![
                        json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]})
                    ]
                )
            )
            .await,
        Err(CodeModeError::Forbidden)
    ));
    let mut input = f.input(
        "email",
        vec![json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]})],
    );
    input.execution_id = Some(ExecutionId::mint());
    assert!(matches!(
        f.service.create(&f.edit(), &f.actions.owner, input).await,
        Err(CodeModeError::NotFound)
    ));
    let wrong_receipt = EntityAccessReceipt::dangerously_assert_authenticated_user(
        f.actions.owner.clone(),
        &f.session.to_string(),
        EntityType::Document,
    );
    assert!(matches!(
        f.service
            .create(
                &wrong_receipt,
                &f.actions.owner,
                f.input(
                    "email",
                    vec![
                        json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]})
                    ]
                )
            )
            .await,
        Err(CodeModeError::Forbidden)
    ));
    f.actions.archived.store(true, Ordering::SeqCst);
    assert!(matches!(
        f.service
            .create(
                &f.edit(),
                &f.actions.owner,
                f.input(
                    "email",
                    vec![
                        json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]})
                    ]
                )
            )
            .await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(f.store.0.lock().unwrap().is_empty());
}
#[tokio::test]
async fn every_saved_change_is_announced_with_its_revision_and_refused_ones_are_not() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    let item = row.items.states()[0].id;
    let edited = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Edit {
                revision: row.revision,
                item,
                draft: Box::new(
                    serde_json::from_value(json!({"kind":"email", "draft": {"subject":"edited", "body":"Hello", "to":[{"email":"ada@example.com"}]}}))
                        .unwrap(),
                ),
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                ReviewDecision::Dismiss {
                    revision: row.revision,
                    items: vec![],
                },
            )
            .await,
        Err(CodeModeError::Conflict)
    ));
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: edited.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    // The send's own save is announced after it lands.
    let announcements = tokio::time::timeout(std::time::Duration::from_secs(3), async {
        loop {
            let announced = f.actions.announced.notified();
            tokio::pin!(announced);
            announced.as_mut().enable();
            let announcements = f.actions.announcements.lock().unwrap().clone();
            if announcements.len() == 4 {
                return announcements;
            }
            announced.await;
        }
    })
    .await
    .expect("the send was announced");

    // Presented, edited, claimed for sending, and sent; the stale dismiss
    // saved nothing.
    assert_eq!(
        announcements,
        vec![(row.id, 1), (row.id, 2), (row.id, 3), (row.id, 4)]
    );
}
#[tokio::test]
async fn double_submit_claims_before_work_and_never_repeats_an_action() {
    let f = Fixture::new();
    f.actions.block_actions.store(true, Ordering::SeqCst);
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    let decision = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    let access = f.edit();
    let (a, b) = tokio::join!(
        f.service
            .decide(&access, &f.actions.owner, row.id, decision.clone()),
        f.service
            .decide(&access, &f.actions.owner, row.id, decision)
    );
    assert_eq!(usize::from(a.is_ok()) + usize::from(b.is_ok()), 1);
    assert!(matches!(a.err().or(b.err()), Some(CodeModeError::Conflict)));
    f.actions.action_started.notified().await;
    assert_eq!(
        f.store.get(f.session, row.id).await.unwrap().items.states()[0].status,
        ReviewItemStatus::Submitting
    );
    f.actions.action_gate.notify_one();
    let final_row = f.settled(row.id).await;
    assert_eq!(
        final_row.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    assert_eq!(f.actions.calls.lock().unwrap().len(), 1);
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                ReviewDecision::Submit {
                    revision: final_row.revision,
                    items: vec![row.items.states()[0].id]
                }
            )
            .await,
        Err(CodeModeError::Conflict)
    ));
}
#[tokio::test]
async fn send_all_preserves_successes_and_ambiguous_failure_without_retries() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"one", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
            json!({"subject":"fail", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
            json!({"subject":"three", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    let completed = f.settled(row.id).await;
    assert_eq!(
        completed
            .items
            .states()
            .iter()
            .map(|i| i.status)
            .collect::<Vec<_>>(),
        vec![
            ReviewItemStatus::Completed,
            ReviewItemStatus::Unknown,
            ReviewItemStatus::Completed
        ]
    );
    assert_eq!(f.actions.calls.lock().unwrap().len(), 3);
    assert_eq!(f.store.2.lock().unwrap().len(), 2);
}
#[tokio::test]
async fn edit_checks_saved_revision_and_draft_bounds_and_dismiss_does_not_execute() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    let edit = |revision, draft: Value| ReviewDecision::Edit {
        revision,
        item: row.items.states()[0].id,
        draft: Box::new(serde_json::from_value(json!({"kind":"email", "draft": draft})).unwrap()),
    };
    let changed = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            edit(
                row.revision,
                json!({"subject":"edited", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
            ),
        )
        .await
        .unwrap();
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                edit(
                    row.revision,
                    json!({"subject":"stale", "body":"Hello", "to":[{"email":"ada@example.com"}]})
                )
            )
            .await,
        Err(CodeModeError::Conflict)
    ));
    assert!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                edit(
                    changed.revision,
                    json!({"subject":"x".repeat(MAX_DRAFT_BYTES), "body":"Hello", "to":[{"email":"ada@example.com"}]})
                )
            )
            .await
            .is_err()
    );
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Dismiss {
                revision: changed.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    let final_row = f.settled(row.id).await;
    assert_eq!(
        final_row.items.states()[0].status,
        ReviewItemStatus::Dismissed
    );
    assert!(f.actions.calls.lock().unwrap().is_empty());
}
#[tokio::test]
async fn list_recovers_stale_claim_without_repeating_external_work() {
    let f = Fixture::new();
    let mut row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    row.items.states_mut()[0].status = ReviewItemStatus::Submitting;
    row.decision = Some(ReviewDecisionContext {
        by: f.actions.owner.to_string(),
        via: DecisionVia::Card,
        revision: row.revision,
        items: vec![row.items.states()[0].id],
    });
    row.updated_at -= STALE_SUBMISSION_MS + 1;
    f.store
        .0
        .lock()
        .unwrap()
        .insert((f.session, row.id.0), row.clone());
    let listed = f.service.list(&f.view(), f.execution).await.unwrap();
    assert_eq!(
        listed[0].items.states()[0].status,
        ReviewItemStatus::Unknown
    );
    assert!(f.actions.calls.lock().unwrap().is_empty());
    let events = f.store.2.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        events[0].notification.event,
        NotificationEvent::ReviewSettled { .. }
    ));
}
#[tokio::test]
async fn read_and_list_never_cross_session_scope_and_creation_is_bounded() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    let other = EntityAccessReceipt::dangerously_assert_authenticated_user(
        f.actions.owner.clone(),
        &macro_uuid::generate_uuid_v7().to_string(),
        EntityType::AgentSession,
    );
    assert!(matches!(
        f.service.read(&other, row.id).await,
        Err(CodeModeError::NotFound)
    ));
    assert!(
        f.service
            .list(&other, f.execution)
            .await
            .unwrap()
            .is_empty()
    );
    let oversized = f.input(
        "email",
        vec![json!({"subject":"x".repeat(MAX_DRAFT_BYTES), "body":"Hello", "to":[{"email":"ada@example.com"}]}); 9],
    );
    assert!(
        f.service
            .create(&f.edit(), &f.actions.owner, oversized)
            .await
            .is_err()
    );
    let one_oversized_draft = f.input(
        "email",
        vec![json!({"subject":"x".repeat(MAX_DRAFT_BYTES), "body":"Hello", "to":[{"email":"ada@example.com"}]})],
    );
    assert!(
        f.service
            .create(&f.edit(), &f.actions.owner, one_oversized_draft)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn an_import_review_keeps_the_source_it_was_presented_with() {
    let f = Fixture::new();
    let row = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await
        .unwrap();
    let item = row.items.states()[0].id;
    let edit = |source| ReviewDecision::Edit {
        revision: row.revision,
        item,
        draft: Box::new(ReviewDraft::Import(ImportDraft {
            copy_skipped: Vec::new(),
            source,
            excluded: vec![],
            shared: vec![],
            personal: vec![],
        })),
    };

    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                edit(ImportReviewSource::Jira)
            )
            .await,
        Err(CodeModeError::Invalid(_))
    ));
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            edit(ImportReviewSource::Notion),
        )
        .await
        .unwrap();
}

#[test]
fn decoding_a_review_is_its_validation_and_errors_name_only_the_location() {
    let email = json!({"subject":"Hi", "body":"Hello", "to":[{"email":"ada@example.com"}]});
    let decoded = decode::<CreateReview>(
        &serde_json::to_vec(&json!({"title":"Emails", "kind":"email", "drafts":[email]})).unwrap(),
    )
    .unwrap();
    assert_eq!(decoded.drafts.kind(), ReviewKind::Email);

    for input in [
        json!({"title":"Emails", "kind":"email", "drafts":[]}),
        json!({"title":"Emails", "kind":"email", "drafts":vec![email.clone(); 101]}),
        json!({"title":"   ", "kind":"email", "drafts":[email]}),
        json!({"title":"Emails", "kind":"email", "drafts":[{"subject":"missing body"}]}),
        json!({"title":"Events", "kind":"calendar", "drafts":[{"title":"missing time"}]}),
        json!({"title":"Import", "kind":"import", "drafts":[{"source":"notion"}, {"source":"jira"}]}),
        json!({"title":"Import", "kind":"import", "drafts":[{"source":"slack"}]}),
        json!({"title":"Import", "kind":"import", "drafts":[{"source":"notion", "write":"everything"}]}),
    ] {
        assert!(
            decode::<CreateReview>(&serde_json::to_vec(&input).unwrap()).is_err(),
            "{input}"
        );
    }

    let secret = "not-an-address-secret";
    let Err(CodeModeError::Invalid(message)) = decode::<CreateReview>(
        &serde_json::to_vec(&json!({
            "title":"Emails",
            "kind":"email",
            "drafts":[{"subject":"Hi", "body":"Hello", "to":[{"email":secret}]}]
        }))
        .unwrap(),
    ) else {
        panic!("an invalid address must not decode");
    };
    assert!(!message.contains(secret), "{message}");
}

#[test]
fn an_import_review_keeps_its_source_and_owner_choices() {
    for source in ["notion", "linear", "jira"] {
        let input = json!({
            "title":"Import",
            "kind":"import",
            "drafts":[{
                "source": source,
                "excluded": ["01a15623-f76d-7ea0-955d-a9ecb91a520e"],
                "shared": ["01a15623-f76d-7ea0-955d-a9ecb91a520f"],
                "personal": ["01a15623-f76d-7ea0-955d-a9ecb91a5210"]
            }]
        });
        let decoded = decode::<CreateReview>(&serde_json::to_vec(&input).unwrap()).unwrap();
        assert_eq!(
            serde_json::to_value(&decoded).unwrap()["drafts"],
            input["drafts"]
        );
    }
}

#[tokio::test]
async fn an_edit_must_match_the_review_kind_and_a_submit_needs_a_complete_draft() {
    let f = Fixture::new();
    let row = f
        .create(vec![json!({"subject":"Hi", "body":"Hello", "to":[]})])
        .await;
    let item = row.items.states()[0].id;
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                ReviewDecision::Edit {
                    revision: row.revision,
                    item,
                    draft: Box::new(ReviewDraft::Import(ImportDraft {
                        copy_skipped: Vec::new(),
                        source: ImportReviewSource::Notion,
                        excluded: vec![],
                        shared: vec![],
                        personal: vec![],
                    })),
                },
            )
            .await,
        Err(CodeModeError::Invalid(_))
    ));

    let Err(CodeModeError::Invalid(message)) = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
    else {
        panic!("a draft without recipients cannot be sent");
    };
    assert_eq!(message, "Add at least one recipient.");
    let unsaved = f.store.get(f.session, row.id).await.unwrap();
    assert_eq!(unsaved.revision, row.revision);
    assert_eq!(unsaved.items.states()[0].status, ReviewItemStatus::Pending);
    assert!(f.actions.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn standalone_presentation_completes_without_approval_or_external_dispatch() {
    let f = Fixture::new();
    let mut input = f.input("email", vec![json!({"subject":"Approve this proposal?", "body":"Hello", "to":[{"email":"ada@example.com"}]})]);
    input.execution_id = None;
    f.actions.block_actions.store(true, Ordering::SeqCst);
    let row = tokio::time::timeout(
        std::time::Duration::from_millis(100),
        f.service.create(&f.edit(), &f.actions.owner, input),
    )
    .await
    .expect("presentation must not await user approval")
    .unwrap();
    assert!(row.execution_id.is_none());
    assert!(row.presented_at.is_some());
    assert_eq!(row.items.states()[0].status, ReviewItemStatus::Pending);
    assert!(f.actions.calls.lock().unwrap().is_empty());
    assert!(f.store.2.lock().unwrap().is_empty());
    assert_eq!(*f.actions.presentations.lock().unwrap(), vec![row.id]);
    f.service.read(&f.view(), row.id).await.unwrap();
    assert_eq!(*f.actions.presentations.lock().unwrap(), vec![row.id]);
}

#[tokio::test]
async fn interrupted_presentation_preserves_review_and_retries_same_identity() {
    let f = Fixture::new();
    f.actions.fail_presentation.store(true, Ordering::SeqCst);
    assert!(
        f.service
            .create(
                &f.edit(),
                &f.actions.owner,
                f.input("email", vec![json!({"subject":"Which?", "body":"Hello", "to":[{"email":"ada@example.com"}]})])
            )
            .await
            .is_err()
    );
    let row = f.store.0.lock().unwrap().values().next().unwrap().clone();
    assert!(row.presented_at.is_none());
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                ReviewDecision::Submit {
                    revision: row.revision,
                    items: vec![]
                },
            )
            .await,
        Err(CodeModeError::Conflict)
    ));
    assert!(f.actions.calls.lock().unwrap().is_empty());
    f.actions.fail_presentation.store(false, Ordering::SeqCst);
    let recovered = f.service.read(&f.view(), row.id).await.unwrap();
    assert!(recovered.presented_at.is_some());
    assert_eq!(recovered.id, row.id);
    assert_eq!(
        *f.actions.presentations.lock().unwrap(),
        vec![row.id, row.id]
    );
    assert_eq!(f.store.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn native_presentation_checks_authenticated_and_current_owner() {
    let f = Fixture::new();
    let mut session = agent_session_core::testing::test_agent_session(f.session);
    // The test session's owner differs from the authoritative review owner.
    let mut input = f.input(
        "email",
        vec![json!({"subject":"Which?", "body":"Hello", "to":[{"email":"ada@example.com"}]})],
    );
    input.execution_id = None;
    assert!(matches!(
        f.service
            .create_for_session(&session, &f.actions.owner, input.clone())
            .await,
        Err(CodeModeError::Forbidden)
    ));
    session.owner_id = f.actions.owner.clone().into();
    let row = f
        .service
        .create_for_session(&session, &f.actions.owner, input.clone())
        .await
        .unwrap();
    assert!(row.execution_id.is_none());
    f.actions.archived.store(true, Ordering::SeqCst);
    assert!(matches!(
        f.service
            .create_for_session(&session, &f.actions.owner, input)
            .await,
        Err(CodeModeError::Forbidden)
    ));
}

#[test]
fn questions_use_acp_instead_of_the_saved_review_contract() {
    assert!(
        serde_json::from_value::<CreateReview>(json!({
            "kind":"question", "title":"Choose", "drafts":[{"question":"Which?"}]
        }))
        .is_err()
    );
}

/// A program prompting for the owner (a code-mode run, a routine step)
/// carries their identity but not their word: its turn cannot decide, and
/// the owner's own turn in the app still can.
#[tokio::test]
async fn a_program_prompted_turn_cannot_decide_but_the_owners_can() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    *f.actions.prompter.lock().unwrap() = Some(TurnPrompter {
        action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
        user: Some(f.actions.owner.clone()),
        kind: agent_session_core::model::PrompterKind::Program,
        client: None,
    });
    let decision = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, decision.clone())
            .await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(f.actions.calls.lock().unwrap().is_empty());
    f.actions.prompter.lock().unwrap().as_mut().unwrap().kind =
        agent_session_core::model::PrompterKind::User;
    f.service
        .decide_for_session(f.session, &f.actions.owner, row.id, decision)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_system_turn_cannot_approve_even_with_owner_credentials() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    *f.actions.prompter.lock().unwrap() = Some(TurnPrompter {
        action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
        user: Some(f.actions.owner.clone()),
        kind: agent_session_core::model::PrompterKind::System,
        client: None,
    });
    let decision = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, decision.clone())
            .await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(f.actions.calls.lock().unwrap().is_empty());
    f.actions.prompter.lock().unwrap().as_mut().unwrap().kind =
        agent_session_core::model::PrompterKind::User;
    f.service
        .decide_for_session(f.session, &f.actions.owner, row.id, decision)
        .await
        .unwrap();
    let settled = f.settled(row.id).await;
    assert_eq!(
        settled.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    let events = f.store.2.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert!(events.iter().all(|event| event.wake));
    assert!(
        matches!(&events[1].notification.event, NotificationEvent::ReviewSettled { settlement: ReviewSettlement::Actions(outcome), .. } if outcome.by == f.actions.owner.as_ref() && outcome.via == DecisionVia::Chat)
    );
}

#[tokio::test]
async fn a_started_import_waits_quietly_for_its_write_to_settle() {
    let f = Fixture::new();
    let input = f.input("import", vec![json!({"source":"notion"})]);
    let row = f
        .service
        .create(&f.edit(), &f.actions.owner, input)
        .await
        .unwrap();

    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    let started = f.settled(row.id).await;

    assert_eq!(
        started.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    let events = f.store.2.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(matches!(
        events[0].notification.event,
        NotificationEvent::ReviewDecided { .. }
    ));
    assert!(!events[0].wake);
}

#[tokio::test]
async fn an_import_that_could_not_start_settles_and_wakes() {
    let f = Fixture::new();
    f.actions.fail_import.store(true, Ordering::SeqCst);
    let input = f.input("import", vec![json!({"source":"notion"})]);
    let row = f
        .service
        .create(&f.edit(), &f.actions.owner, input)
        .await
        .unwrap();

    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    let ended = f.settled(row.id).await;

    assert_eq!(ended.items.states()[0].status, ReviewItemStatus::Unknown);
    let events = f.store.2.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert!(!events[0].wake);
    assert!(matches!(
        events[1].notification.event,
        NotificationEvent::ReviewSettled {
            settlement: ReviewSettlement::Actions(_),
            ..
        }
    ));
    assert!(events[1].wake);
}

#[tokio::test]
async fn dismissing_an_import_wakes_the_session() {
    let f = Fixture::new();
    let input = f.input("import", vec![json!({"source":"notion"})]);
    let row = f
        .service
        .create(&f.edit(), &f.actions.owner, input)
        .await
        .unwrap();

    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Dismiss {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();

    let events = f.store.2.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].wake);
    assert!(f.actions.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn requester_reviews_are_decided_and_executed_only_with_their_account() {
    let f = Fixture::new();
    let requester = MacroUserIdStr::try_from_email("requester@example.com").unwrap();
    let access = EntityAccessReceipt::dangerously_assert_authenticated_user(
        requester.clone(),
        &f.session.to_string(),
        EntityType::AgentSession,
    );
    let row = f
        .service
        .create(
            &access,
            &requester,
            f.input("email", vec![json!({"subject":"requester draft", "body":"Hello", "to":[{"email":"ada@example.com"}]})]),
        )
        .await
        .unwrap();
    assert_eq!(row.acting_user, requester);
    let decision = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    assert!(matches!(
        f.service
            .decide(&f.edit(), &f.actions.owner, row.id, decision.clone())
            .await,
        Err(CodeModeError::Forbidden)
    ));
    f.service
        .decide(&access, &requester, row.id, decision)
        .await
        .unwrap();
    let settled = f.settled(row.id).await;
    assert_eq!(
        settled.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    assert_eq!(
        *f.actions.actors.lock().unwrap(),
        vec![requester.to_string()]
    );
}

#[tokio::test]
async fn a_chat_submit_waits_until_the_review_is_approvable() {
    let f = Fixture::new();
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    *f.actions.prompter.lock().unwrap() = Some(TurnPrompter {
        action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
        user: Some(f.actions.owner.clone()),
        kind: agent_session_core::model::PrompterKind::User,
        client: None,
    });
    let submit = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    f.actions.approvable.store(false, Ordering::SeqCst);

    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, submit.clone())
            .await,
        Err(CodeModeError::NotApprovable(_))
    ));
    let unsaved = f.store.get(f.session, row.id).await.unwrap();
    assert_eq!(unsaved.revision, row.revision);
    assert_eq!(unsaved.items.states()[0].status, ReviewItemStatus::Pending);
    assert!(f.actions.calls.lock().unwrap().is_empty());

    f.actions.approvable.store(true, Ordering::SeqCst);
    let approved = f
        .service
        .decide_for_session(f.session, &f.actions.owner, row.id, submit)
        .await
        .unwrap();
    assert_eq!(approved.decision.unwrap().via, DecisionVia::Chat);
    let settled = f.settled(row.id).await;
    assert_eq!(
        settled.items.states()[0].status,
        ReviewItemStatus::Completed
    );
}

fn a_view() -> Value {
    json!({ "title": "Launch", "widgets": [{ "type": "md", "markdown": "Shipped." }] })
}

#[tokio::test]
async fn a_view_is_presented_to_the_session_and_nothing_is_saved() {
    let f = Fixture::new();
    f.service
        .present_view(
            &f.edit(),
            &f.actions.owner,
            PresentView {
                view: a_view(),
                execution_id: Some(f.execution),
            },
        )
        .await
        .unwrap();
    let views = f.actions.views.lock().unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].0, f.session);
    assert_eq!(
        views[0].1.view,
        dynamic_ui::View {
            title: Some("Launch".to_owned()),
            widgets: vec![dynamic_ui::Widget::Md {
                markdown: "Shipped.".to_owned()
            }],
        }
    );
    assert!(f.store.0.lock().unwrap().is_empty());
    assert!(f.store.2.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_view_the_renderer_would_not_draw_is_turned_back_with_what_to_fix() {
    let f = Fixture::new();
    let widgets = (0..12)
        .map(|_| json!({ "type": "slides" }))
        .collect::<Vec<_>>();
    let Err(CodeModeError::Invalid(message)) = f
        .service
        .present_view(
            &f.edit(),
            &f.actions.owner,
            PresentView {
                view: json!({ "widgets": widgets }),
                execution_id: None,
            },
        )
        .await
    else {
        panic!("the view is turned back");
    };
    assert_eq!(
        message,
        "The view was not presented: it does not match the PresentView schema. view.widgets[0].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`. Fix it and present the whole view again."
    );
    assert!(f.actions.views.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_oversized_view_is_turned_back() {
    let f = Fixture::new();
    let view = json!({ "widgets": [{ "type": "md", "markdown": "x".repeat(40 * 1024) }] });
    assert!(matches!(
        f.service
            .present_view(
                &f.edit(),
                &f.actions.owner,
                PresentView {
                    view,
                    execution_id: None
                }
            )
            .await,
        Err(CodeModeError::Invalid(message)) if message.contains("over the 32768-byte limit")
    ));
    assert!(f.actions.views.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_view_is_presented_only_by_its_session_and_execution() {
    let f = Fixture::new();
    let stranger = MacroUserIdStr::parse_from_str("macro|other@macro.local")
        .unwrap()
        .into_owned();
    let input = |execution_id| PresentView {
        view: a_view(),
        execution_id,
    };
    assert!(matches!(
        f.service
            .present_view(&f.edit(), &stranger, input(None))
            .await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        f.service
            .present_view(
                &f.edit(),
                &f.actions.owner,
                input(Some(ExecutionId::mint()))
            )
            .await,
        Err(CodeModeError::NotFound)
    ));
    assert!(f.actions.views.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_review_that_cannot_be_presented_is_never_saved() {
    let f = Fixture::new();
    *f.actions.refuse_presentation.lock().unwrap() = Some("the import plan failed".into());
    let refused = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await;
    match refused {
        Err(CodeModeError::Invalid(reason)) => assert_eq!(reason, "the import plan failed"),
        Err(error) => panic!("expected the refusal, got {error:?}"),
        Ok(_) => panic!("a refused review was created"),
    }
    assert!(f.store.0.lock().unwrap().is_empty(), "nothing is saved");
    assert!(f.actions.presentations.lock().unwrap().is_empty());

    // Listing the execution's reviews is unaffected, and a later review
    // presents as usual.
    *f.actions.refuse_presentation.lock().unwrap() = None;
    let row = f
        .create(vec![
            json!({"subject":"x", "body":"Hello", "to":[{"email":"ada@example.com"}]}),
        ])
        .await;
    let listed = f.service.list(&f.view(), f.execution).await.unwrap();
    assert_eq!(
        listed.iter().map(|row| row.id).collect::<Vec<_>>(),
        vec![row.id]
    );
}

#[tokio::test]
async fn a_saved_review_that_can_never_be_presented_is_dismissed_and_not_retried() {
    let f = Fixture::new();
    // The plan failed after the pre-check, while the review was being saved.
    *f.actions.unpresentable.lock().unwrap() = Some("the import plan failed".into());
    let refused = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await;
    match refused {
        Err(CodeModeError::Unpresentable(reason)) => assert_eq!(reason, "the import plan failed"),
        Err(error) => panic!("expected the refusal, got {error:?}"),
        Ok(_) => panic!("an unpresentable review was presented"),
    }

    // Reads and lists return it settled instead of presenting it again.
    *f.actions.unpresentable.lock().unwrap() = None;
    let listed = f.service.list(&f.view(), f.execution).await.unwrap();
    let [saved] = listed.as_slice() else {
        panic!("expected the one saved review");
    };
    assert_eq!(saved.presented_at, None);
    let state = &saved.items.states()[0];
    assert_eq!(state.status, ReviewItemStatus::Dismissed);
    assert_eq!(state.error.as_deref(), Some("the import plan failed"));
    let read = f.service.read(&f.view(), saved.id).await.unwrap();
    assert_eq!(read.presented_at, None);
    assert_eq!(
        f.actions.presentations.lock().unwrap().len(),
        1,
        "presented once"
    );
}

#[tokio::test]
async fn the_card_cannot_approve_a_review_that_is_not_approvable() {
    let f = Fixture::new();
    let row = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await
        .unwrap();
    // The plan failed or was replaced after the card was shown.
    f.actions.approvable.store(false, Ordering::SeqCst);

    let refused = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await;
    match refused {
        Err(CodeModeError::NotApprovable(_)) => {}
        Err(error) => panic!("expected a typed refusal, got {error:?}"),
        Ok(_) => panic!("the card approved a plan that cannot be written"),
    }
    let unsaved = f.store.get(f.session, row.id).await.unwrap();
    assert_eq!(unsaved.revision, row.revision);
    assert_eq!(unsaved.items.states()[0].status, ReviewItemStatus::Pending);
    assert!(
        f.actions.calls.lock().unwrap().is_empty(),
        "no import started"
    );
}

#[tokio::test]
async fn a_read_that_finds_a_review_can_never_be_presented_returns_it_settled() {
    let f = Fixture::new();
    // Presentation fails once for a passing reason, so the review is saved
    // unpresented; by the next read it can never be presented.
    f.actions.fail_presentation.store(true, Ordering::SeqCst);
    let saved = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await;
    assert!(saved.is_err());
    f.actions.fail_presentation.store(false, Ordering::SeqCst);
    *f.actions.unpresentable.lock().unwrap() = Some("the import plan failed".into());

    let listed = f.service.list(&f.view(), f.execution).await.unwrap();
    let [record] = listed.as_slice() else {
        panic!("expected the one saved review");
    };
    assert_eq!(record.presented_at, None);
    assert_eq!(record.items.states()[0].status, ReviewItemStatus::Dismissed);
    assert_eq!(
        record.items.states()[0].error.as_deref(),
        Some("the import plan failed")
    );
    let read = f.service.read(&f.view(), record.id).await.unwrap();
    assert_eq!(read.items.states()[0].status, ReviewItemStatus::Dismissed);
}

#[tokio::test]
async fn an_import_the_fence_refuses_goes_back_to_pending_with_why() {
    let f = Fixture::new();
    // Approvable when submitted; the plan failed before the write started.
    f.actions.refuse_import.store(true, Ordering::SeqCst);
    let row = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await
        .unwrap();
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();

    let settled = f.settled(row.id).await;
    let state = &settled.items.states()[0];
    assert_eq!(state.status, ReviewItemStatus::Pending, "nothing started");
    {
        let events = f.store.2.lock().unwrap();
        let last = events.last().expect("a settlement");
        assert!(
            matches!(&last.notification.event, NotificationEvent::ReviewSettled { settlement: ReviewSettlement::Actions(outcome), .. } if outcome.outcome == DecisionOutcome::Refused),
            "{:?}",
            last.notification.event
        );
    }
    assert_eq!(
        state.error.as_deref(),
        Some("The import was not started: the import plan failed.")
    );

    // Approved again once the plan is ready: the old reason is gone.
    f.actions.refuse_import.store(false, Ordering::SeqCst);
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: settled.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    let approved = f.settled(row.id).await;
    assert_eq!(
        approved.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    assert_eq!(approved.items.states()[0].error, None);
}

#[tokio::test]
async fn dismissing_a_review_lets_go_of_what_it_held() {
    let f = Fixture::new();
    let row = f
        .service
        .create(
            &f.edit(),
            &f.actions.owner,
            f.input("import", vec![json!({"source":"notion"})]),
        )
        .await
        .unwrap();
    f.service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Dismiss {
                revision: row.revision,
                items: vec![],
            },
        )
        .await
        .unwrap();
    assert_eq!(*f.actions.released.lock().unwrap(), vec![row.id]);
}

/// The session that reported this: the user said yes while the plan was
/// still being made, the plan became ready in a system turn, and only the
/// card started it.
#[tokio::test]
async fn an_early_yes_to_an_import_starts_nothing_and_a_yes_once_ready_starts_it_once() {
    let f = Fixture::new();
    let input = f.input("import", vec![json!({"source":"notion"})]);
    let row = f
        .service
        .create(&f.edit(), &f.actions.owner, input)
        .await
        .unwrap();
    let submit = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    let prompted_by = |kind| {
        *f.actions.prompter.lock().unwrap() = Some(TurnPrompter {
            action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
            user: Some(f.actions.owner.clone()),
            kind,
            client: None,
        });
    };

    // "yes" while the plan is still being made.
    prompted_by(agent_session_core::model::PrompterKind::User);
    f.actions.approvable.store(false, Ordering::SeqCst);
    let early = f
        .service
        .decide_for_session(f.session, &f.actions.owner, row.id, submit.clone())
        .await;
    let Err(CodeModeError::NotApprovable(why)) = early else {
        panic!("{:?}", early.map(|record| record.revision));
    };
    assert_eq!(
        why,
        // The card shows this too, so it speaks to the owner.
        "This plan isn't ready to approve yet, so nothing was started. Approve it once it's ready."
    );

    // The plan is ready, announced in a system turn: the early yes did not
    // carry, and that turn cannot approve it either.
    f.actions.approvable.store(true, Ordering::SeqCst);
    prompted_by(agent_session_core::model::PrompterKind::System);
    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, submit.clone())
            .await,
        Err(CodeModeError::Forbidden)
    ));
    let waiting = f.store.get(f.session, row.id).await.unwrap();
    assert_eq!(waiting.revision, row.revision);
    assert_eq!(waiting.items.states()[0].status, ReviewItemStatus::Pending);
    assert!(f.actions.calls.lock().unwrap().is_empty());

    // A yes once it is ready starts exactly the ready revision, once.
    prompted_by(agent_session_core::model::PrompterKind::User);
    f.service
        .decide_for_session(f.session, &f.actions.owner, row.id, submit.clone())
        .await
        .unwrap();
    let started = f.settled(row.id).await;
    assert_eq!(
        started.items.states()[0].status,
        ReviewItemStatus::Completed
    );
    assert_eq!(started.decision.unwrap().revision, row.revision);
    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, submit)
            .await,
        Err(CodeModeError::Conflict)
    ));
    assert_eq!(*f.actions.calls.lock().unwrap(), vec!["import".to_string()]);
}

#[tokio::test]
async fn external_dependencies_are_seeded_into_the_saved_presented_draft() {
    let f = Fixture::new();
    let dependency = Uuid::from_u128(42);
    *f.actions.dependency.lock().unwrap() = Some(dependency);
    let input = decode::<CreateReview>(
        &serde_json::to_vec(
            &json!({"title":"Import", "kind":"import", "drafts":[{"source":"notion"}]}),
        )
        .unwrap(),
    )
    .unwrap();
    let record = f
        .service
        .create(&f.edit(), &f.actions.owner, input)
        .await
        .unwrap();
    let ReviewItems::Import(items) = &record.items else {
        panic!("import review");
    };
    assert_eq!(items[0].draft.excluded, vec![dependency]);
    let saved = f.store.get(f.session, record.id).await.unwrap();
    let ReviewItems::Import(items) = &saved.items else {
        panic!("import review");
    };
    assert_eq!(items[0].draft.excluded, vec![dependency]);
}

const DELETED_COMPANY: &str = "01a15623-f76d-7ea0-955d-a9ecb91a520e";
const DELETED_PERSON: &str = "01a15623-f76d-7ea0-955d-a9ecb91a520f";

impl Fixture {
    async fn crm_deletion(&self) -> Result<ReviewRecord, CodeModeError> {
        self.service
            .create(
                &self.edit(),
                &self.actions.owner,
                self.input(
                    "crm_deletion",
                    vec![json!({"records": [
                        {"type": "company", "id": DELETED_COMPANY},
                        {"type": "contact", "id": DELETED_PERSON},
                    ]})],
                ),
            )
            .await
    }
}

/// The card shows what the deletion takes as the person who decides, so the
/// counts are taken as them before the review is saved; a refusal (their
/// role can't delete, or a record they can't see) saves nothing.
#[tokio::test]
async fn a_crm_deletion_is_counted_as_its_person_before_it_is_saved() {
    let f = Fixture::new();
    let row = f.crm_deletion().await.unwrap();
    let item = crm_deletion(&row);
    assert_eq!(item.draft.preview, Some(deletion_preview("r1")));
    // Mail sync added the company, so blocking its mail starts checked.
    assert_eq!(item.draft.block_domains, None);
    assert!(item.draft.blocks_domains());
    assert!(item.draft.request_key.is_some());
    assert_eq!(
        *f.actions.counted_as.lock().unwrap(),
        vec![f.actions.owner.to_string()]
    );

    *f.actions.refuse_counting.lock().unwrap() = Some("a record is unavailable".into());
    assert!(matches!(
        f.crm_deletion().await,
        Err(CodeModeError::Invalid(reason)) if reason == "a record is unavailable"
    ));
    assert_eq!(f.store.0.lock().unwrap().len(), 1);
    assert_eq!(*f.actions.presentations.lock().unwrap(), vec![row.id]);
}

/// Only the card shows the counts and the mail-block choice, so chat can't
/// approve a deletion, and as with CRM's Delete only the person's own session
/// can, not an API key or token of theirs; the card deletes as that person.
#[tokio::test]
async fn a_crm_deletion_is_approved_only_in_its_card() {
    let f = Fixture::new();
    let row = f.crm_deletion().await.unwrap();
    *f.actions.prompter.lock().unwrap() = Some(TurnPrompter {
        action_id: agent_runtime_protocol_core::action::AgentActionId::mint(),
        user: Some(f.actions.owner.clone()),
        kind: agent_session_core::model::PrompterKind::User,
        client: None,
    });
    let submit = ReviewDecision::Submit {
        revision: row.revision,
        items: vec![],
    };
    assert!(matches!(
        f.service
            .decide_for_session(f.session, &f.actions.owner, row.id, submit.clone())
            .await,
        Err(CodeModeError::Invalid(reason)) if reason == CARD_ONLY
    ));
    assert!(matches!(
        f.service
            .decide(&f.edit(), &f.actions.owner, row.id, submit.clone())
            .await,
        Err(CodeModeError::Invalid(reason)) if reason == CARD_ONLY
    ));
    assert!(f.actions.calls.lock().unwrap().is_empty());

    f.service
        .decide_from(
            &f.edit(),
            &f.actions.owner,
            row.id,
            submit,
            CardCaller::PersonSession,
        )
        .await
        .unwrap();
    let done = f.settled(row.id).await;
    let item = crm_deletion(&done);
    assert_eq!(item.state.status, ReviewItemStatus::Completed);
    assert_eq!(
        item.result.as_ref().unwrap().blocked_domains,
        ["acme.example"]
    );
    assert_eq!(*f.actions.calls.lock().unwrap(), ["delete"]);
    assert_eq!(
        *f.actions.actors.lock().unwrap(),
        [f.actions.owner.to_string()]
    );
}

/// Records that changed since the count are counted again, as the app's
/// Delete does: nothing is deleted, and the new counts wait in the card
/// for the person to approve again.
#[tokio::test]
async fn a_crm_deletion_whose_records_changed_waits_with_new_counts() {
    let f = Fixture::new();
    let row = f.crm_deletion().await.unwrap();
    let first_key = crm_deletion(&row).draft.request_key;
    f.actions.stale_deletions.store(1, Ordering::SeqCst);
    f.service
        .decide_from(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: row.revision,
                items: vec![],
            },
            CardCaller::PersonSession,
        )
        .await
        .unwrap();
    let recounted = f.settled(row.id).await;
    let item = crm_deletion(&recounted);
    assert_eq!(item.state.status, ReviewItemStatus::Pending);
    assert_eq!(item.state.error.as_deref(), Some(RECOUNTED));
    assert_eq!(item.draft.preview, Some(deletion_preview("r2")));
    assert_ne!(item.draft.request_key, first_key);
    assert_eq!(review_outcome(&recounted).outcome, DecisionOutcome::Refused);

    f.service
        .decide_from(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Submit {
                revision: recounted.revision,
                items: vec![],
            },
            CardCaller::PersonSession,
        )
        .await
        .unwrap();
    let done = f.settled(row.id).await;
    assert_eq!(
        crm_deletion(&done).state.status,
        ReviewItemStatus::Completed
    );
    assert_eq!(*f.actions.calls.lock().unwrap(), ["delete", "delete"]);
}

/// A deletion the CRM didn't answer may have gone through, so approving again
/// sends the same request key, and the mail-block choice holds until then,
/// as when Delete retries an unanswered deletion.
#[tokio::test]
async fn an_unanswered_crm_deletion_is_approved_again_as_it_was() {
    let f = Fixture::new();
    let row = f.crm_deletion().await.unwrap();
    let key = crm_deletion(&row).draft.request_key;
    f.actions.unanswered_deletions.store(1, Ordering::SeqCst);
    let submit = |revision| ReviewDecision::Submit {
        revision,
        items: vec![],
    };
    f.service
        .decide_from(
            &f.edit(),
            &f.actions.owner,
            row.id,
            submit(row.revision),
            CardCaller::PersonSession,
        )
        .await
        .unwrap();
    let unanswered = f.settled(row.id).await;
    let item = crm_deletion(&unanswered);
    assert_eq!(item.state.status, ReviewItemStatus::Pending);
    assert_eq!(item.state.error.as_deref(), Some(UNCONFIRMED));
    assert!(item.draft.unconfirmed);
    assert_eq!(item.draft.request_key, key);

    let choose = |revision, block_domains| ReviewDecision::Edit {
        revision,
        item: row.items.states()[0].id,
        draft: Box::new(ReviewDraft::CrmDeletion(CrmDeletionChoice {
            block_domains,
        })),
    };
    assert!(matches!(
        f.service
            .decide(
                &f.edit(),
                &f.actions.owner,
                row.id,
                choose(unanswered.revision, false)
            )
            .await,
        Err(CodeModeError::Invalid(_))
    ));
    let kept = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            choose(unanswered.revision, true),
        )
        .await
        .unwrap();

    f.service
        .decide_from(
            &f.edit(),
            &f.actions.owner,
            row.id,
            submit(kept.revision),
            CardCaller::PersonSession,
        )
        .await
        .unwrap();
    let done = f.settled(row.id).await;
    let item = crm_deletion(&done);
    assert_eq!(item.state.status, ReviewItemStatus::Completed);
    assert_eq!(
        item.result.as_ref().unwrap().blocked_domains,
        ["acme.example"]
    );
    assert_eq!(*f.actions.calls.lock().unwrap(), ["delete", "delete"]);
}

/// The person chooses only whether to block mail; the records and their
/// counts stay as the server took them.
#[tokio::test]
async fn a_crm_deletion_edit_changes_only_the_mail_block_choice() {
    let f = Fixture::new();
    let row = f.crm_deletion().await.unwrap();
    let before = crm_deletion(&row).draft.clone();
    let edited = f
        .service
        .decide(
            &f.edit(),
            &f.actions.owner,
            row.id,
            ReviewDecision::Edit {
                revision: row.revision,
                item: row.items.states()[0].id,
                draft: Box::new(ReviewDraft::CrmDeletion(CrmDeletionChoice {
                    block_domains: false,
                })),
            },
        )
        .await
        .unwrap();
    let after = &crm_deletion(&edited).draft;
    assert_eq!(after.block_domains, Some(false));
    assert!(!after.blocks_domains());
    assert_eq!(after.records, before.records);
    assert_eq!(after.preview, before.preview);
    assert_eq!(after.request_key, before.request_key);
}

/// An agent names records and may suggest the mail block; it can't supply
/// counts or a request key, repeat a record, or name none or too many.
#[test]
fn a_crm_deletion_request_names_only_records() {
    let company = json!({"type": "company", "id": DELETED_COMPANY});
    let request = |draft: Value| {
        decode::<CreateReview>(
            &serde_json::to_vec(
                &json!({"title": "Delete", "kind": "crm_deletion", "drafts": [draft]}),
            )
            .unwrap(),
        )
    };
    assert_eq!(
        request(json!({"records": [company], "blockDomains": true}))
            .unwrap()
            .drafts
            .kind(),
        ReviewKind::CrmDeletion
    );
    let many: Vec<Value> = (0..=MAX_CRM_DELETION_RECORDS)
        .map(|_| json!({"type": "contact", "id": macro_uuid::generate_uuid_v7()}))
        .collect();
    for draft in [
        json!({"records": [company], "preview": {"companies": 0}}),
        json!({"records": [company], "requestKey": DELETED_PERSON}),
        json!({"records": [company, company]}),
        json!({"records": []}),
        json!({"records": many}),
        json!({"records": [{"type": "deal", "id": DELETED_COMPANY}]}),
    ] {
        assert!(request(draft.clone()).is_err(), "{draft}");
    }
}
