//! In-memory ports for domain policy tests. PostgreSQL locking/fencing has its
//! own integration coverage in the repository adapter.

#![cfg_attr(not(test), allow(dead_code, unused_imports))]

use super::condition::{ConditionError, ConditionVerdict, EventConditionCheck};
use super::*;
use crate::{
    event_trigger::{ActionTrigger, EventPayload},
    models::{ActionKind, RunVisibility, ScheduledAction},
};
use entity_access_core::models::{AccessLevel, Entity, EntityPermission};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

pub fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|routine-owner@macro.com").unwrap()
}

pub fn incoming() -> IncomingEvent {
    IncomingEvent {
        event_id: generate_uuid_v7(),
        schema_version: 1,
        routine_id: None,
        cascade: None,
        agent_correlation_id: None,
        payload: EventPayload::Document(
            serde_json::from_value(json!({
                "event_type":"document.updated", "metadata": {
                    "document_id": generate_uuid_v7(), "owner":"macro|event-actor@macro.com",
                    "actor_user_id":"macro|event-actor@macro.com", "share_permission_updated":false
                }
            }))
            .unwrap(),
        ),
    }
}

pub fn configuration() -> EventActionConfiguration {
    EventActionConfiguration {
        action_id: generate_uuid_v7(),
        owner: Owner::User(user()),
        enabled: true,
        revision: ConfigurationRevision::INITIAL,
        filters: serde_json::from_value(
            json!([{"events":["document.updated", "channel.created"]}]),
        )
        .unwrap(),
        activated_at: Utc::now() - chrono::Duration::days(1),
        parent_id: None,
        automated_runs: None,
    }
}

pub fn pending(configuration: &EventActionConfiguration) -> PendingEventRun {
    PendingEventRun {
        action_id: configuration.action_id,
        revision: configuration.revision,
        event: incoming().normalize().unwrap(),
        admitted_at: Utc::now(),
        traceparent: None,
    }
}

pub fn capability(owner: MacroUserIdStr<'static>, event: &EventReference) -> EventAccessCapability {
    match event.source() {
        EventSource::Github(delivery) => {
            return EventAccessCapability::GithubInstallation {
                owner,
                installation_id: delivery.installation_id,
            };
        }
        EventSource::Entity { .. } => {}
    }
    let entity = Entity {
        entity_id: event.entity_id().unwrap().to_string(),
        entity_type: match event.entity_type() {
            EventEntityType::Document => EntityType::Document,
            EventEntityType::Channel => EntityType::Channel,
            EventEntityType::EmailThread => EntityType::EmailThread,
            EventEntityType::Call => EntityType::Call,
            EventEntityType::GithubInstallation => {
                unreachable!("external events returned above")
            }
        },
    };
    match event.entity_type() {
        EventEntityType::Document => EventAccessCapability::Document(
            EntityAccessReceipt::try_new_authenticated_user(
                owner,
                entity,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                },
            )
            .unwrap(),
        ),
        EventEntityType::Channel => EventAccessCapability::Channel(
            EntityAccessReceipt::try_new_authenticated_user(
                owner,
                entity,
                EntityPermission::ChannelViewOnly,
            )
            .unwrap(),
        ),
        EventEntityType::EmailThread => EventAccessCapability::EmailThread(
            EntityAccessReceipt::try_new_authenticated_user(
                owner,
                entity,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                },
            )
            .unwrap(),
        ),
        EventEntityType::Call => EventAccessCapability::Call(
            EntityAccessReceipt::try_new_authenticated_user(
                owner,
                entity,
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::View,
                },
            )
            .unwrap(),
        ),
        EventEntityType::GithubInstallation => {
            unreachable!("external events returned above")
        }
    }
}

#[derive(Default)]
pub struct Access {
    pub denied: Mutex<bool>,
    pub unavailable: Mutex<bool>,
    pub override_receipt: Mutex<Option<EventAccessCapability>>,
    pub calls: Mutex<Vec<MacroUserIdStr<'static>>>,
}
impl CurrentOwnerAccess for Access {
    async fn authorize(
        &self,
        owner: &MacroUserIdStr<'static>,
        event: &EventReference,
    ) -> Result<Option<EventAccessCapability>, Report> {
        self.calls.lock().unwrap().push(owner.clone());
        if *self.unavailable.lock().unwrap() {
            return Err(rootcause::report!("access unavailable"));
        }
        if *self.denied.lock().unwrap() {
            return Ok(None);
        }
        Ok(Some(
            self.override_receipt
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| capability(owner.clone(), event)),
        ))
    }
}

/// Inbox delegations as (owner, inbox, delegate) edges.
#[derive(Default)]
pub struct Delegates {
    pub edges: Mutex<Vec<(MacroUserIdStr<'static>, Uuid, MacroUserIdStr<'static>)>>,
    pub unavailable: Mutex<bool>,
    pub calls: Mutex<Vec<(MacroUserIdStr<'static>, Uuid)>>,
}
impl InboxDelegates for Delegates {
    async fn delegates(
        &self,
        owner: &MacroUserIdStr<'static>,
        link_id: Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        self.calls.lock().unwrap().push((owner.clone(), link_id));
        if *self.unavailable.lock().unwrap() {
            return Err(rootcause::report!("delegations unavailable"));
        }
        Ok(self
            .edges
            .lock()
            .unwrap()
            .iter()
            .filter(|(edge_owner, edge_link, _)| edge_owner == owner && *edge_link == link_id)
            .map(|(_, _, delegate)| delegate.clone())
            .collect())
    }
}

#[derive(Default)]
pub struct State {
    pub configurations: Vec<EventActionConfiguration>,
    pub pending: Vec<PendingEventRun>,
    pub started: Vec<(PendingEventRun, ClaimToken, DateTime<Utc>)>,
    pub finished: Vec<(EventRunKey, EventRunOutcome)>,
    pub history: Vec<ActionExecutionRecord>,
    pub pages: Vec<Option<Uuid>>,
    pub fail_page: Option<usize>,
    pub fail_claim: bool,
    pub lose_claim: bool,
    pub fail_finalize: bool,
    pub disable_after_claim: bool,
    /// Lineage rows of admitted runs another run's change started.
    pub lineage: Vec<(EventRunKey, crate::cascade::CascadeAdmission)>,
    /// Refused triggers, as recorded.
    pub blocked: Vec<BlockedTrigger>,
}
#[derive(Default)]
pub struct Repo(pub Mutex<State>);
impl EventRunRepository for Repo {
    async fn candidate_actions(
        &self,
        _: &EventReference,
        after: Option<Uuid>,
        limit: PageSize,
    ) -> Result<CandidateActionPage, Report> {
        let mut state = self.0.lock().unwrap();
        state.pages.push(after);
        if state.fail_page == Some(state.pages.len()) {
            return Err(rootcause::report!("page unavailable"));
        }
        let mut configs = state.configurations.clone();
        configs.sort_by_key(|config| config.action_id);
        let configurations: Vec<_> = configs
            .into_iter()
            .filter(|config| after.is_none_or(|id| config.action_id > id))
            .take(limit.get().into())
            .collect();
        Ok(CandidateActionPage {
            next_after: configurations.last().map(|config| config.action_id),
            configurations,
        })
    }
    async fn current_configuration(
        &self,
        id: Uuid,
    ) -> Result<Option<EventActionConfiguration>, Report> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .configurations
            .iter()
            .find(|c| c.action_id == id)
            .cloned())
    }
    async fn admit(
        &self,
        id: Uuid,
        revision: ConfigurationRevision,
        event: &EventReference,
        cascade: Option<CountedAdmission>,
    ) -> Result<AdmissionResult, Report> {
        let mut state = self.0.lock().unwrap();
        if let Some(counted) = cascade {
            let children = state
                .lineage
                .iter()
                .filter(|(_, row)| row.parent_run_id == counted.admission.parent_run_id)
                .count();
            let runs = state
                .lineage
                .iter()
                .filter(|(_, row)| row.cascade_id == counted.admission.cascade_id)
                .count();
            if let Err(reason) = crate::cascade::counted(
                u16::try_from(children).unwrap_or(u16::MAX),
                u16::try_from(runs).unwrap_or(u16::MAX),
                &counted.limits,
            ) {
                return Ok(AdmissionResult::Blocked(reason));
            }
        }
        let pending = PendingEventRun {
            action_id: id,
            revision,
            event: event.clone(),
            admitted_at: Utc::now(),
            traceparent: None,
        };
        if state.pending.iter().any(|p| p.key() == pending.key())
            || state
                .started
                .iter()
                .any(|(p, _, _)| p.key() == pending.key())
            || state.finished.iter().any(|(key, _)| *key == pending.key())
        {
            return Ok(AdmissionResult::AlreadyPresent);
        }
        if let Some(counted) = cascade {
            state.lineage.push((pending.key(), counted.admission));
        }
        state.pending.push(pending);
        Ok(AdmissionResult::Admitted)
    }
    async fn record_blocked(
        &self,
        blocked: BlockedTrigger,
    ) -> Result<Option<crate::cascade::RefusalNotice>, Report> {
        self.0.lock().unwrap().blocked.push(blocked);
        Ok(None)
    }
    async fn is_admitted(&self, key: EventRunKey) -> Result<bool, Report> {
        let state = self.0.lock().unwrap();
        Ok(state.pending.iter().any(|p| p.key() == key)
            || state.started.iter().any(|(p, _, _)| p.key() == key)
            || state.finished.iter().any(|(finished, _)| *finished == key))
    }
    async fn recent_admissions(
        &self,
        id: Uuid,
        since: DateTime<Utc>,
        limit: u16,
    ) -> Result<u16, Report> {
        let state = self.0.lock().unwrap();
        let keys = state
            .pending
            .iter()
            .map(PendingEventRun::key)
            .chain(state.started.iter().map(|(p, _, _)| p.key()))
            .chain(state.finished.iter().map(|(key, _)| *key));
        let count = keys
            .filter(|key| key.action_id == id && key.event_id.published_at() >= since)
            .count();
        Ok(u16::try_from(count).unwrap_or(u16::MAX).min(limit))
    }
    async fn pending_runs(&self, limit: PageSize) -> Result<Vec<PendingEventRun>, Report> {
        let state = self.0.lock().unwrap();
        let mut actions = Vec::new();
        Ok(state
            .pending
            .iter()
            .filter(|p| {
                if actions.contains(&p.action_id)
                    || state
                        .started
                        .iter()
                        .any(|(s, _, _)| s.action_id == p.action_id)
                {
                    return false;
                }
                actions.push(p.action_id);
                true
            })
            .take(limit.get().into())
            .cloned()
            .collect())
    }
    async fn claim(
        &self,
        run: AuthorizedEventRun,
        token: ClaimToken,
        started_at: DateTime<Utc>,
        deadline: DateTime<Utc>,
    ) -> Result<Option<ClaimedEventRun>, Report> {
        let mut state = self.0.lock().unwrap();
        if state.fail_claim {
            return Err(rootcause::report!("claim unavailable"));
        }
        if state.lose_claim
            || state
                .started
                .iter()
                .any(|(p, _, _)| p.action_id == run.pending.action_id)
        {
            return Ok(None);
        }
        let Some(config) = state
            .configurations
            .iter()
            .find(|c| c.action_id == run.pending.action_id)
            .cloned()
        else {
            return Ok(None);
        };
        if config.check_pending(&run.pending).is_err() {
            return Ok(None);
        }
        let Some(index) = state
            .pending
            .iter()
            .position(|p| p.action_id == run.pending.action_id)
        else {
            return Ok(None);
        };
        if state.pending[index].key() != run.pending.key() {
            return Ok(None);
        }
        state.pending.remove(index);
        state.started.push((run.pending.clone(), token, deadline));
        if state.disable_after_claim {
            state
                .configurations
                .iter_mut()
                .find(|c| c.action_id == config.action_id)
                .unwrap()
                .enabled = false;
        }
        let cascade = state
            .lineage
            .iter()
            .find(|(key, _)| *key == run.pending.key())
            .map(|(_, admission)| *admission);
        Ok(Some(ClaimedEventRun {
            cascade,
            run,
            token,
            started_at,
            deadline,
            action: ScheduledAction {
                armed_by: None,
                id: Some(config.action_id),
                owner: config.owner,
                name: "routine".into(),
                trigger: ActionTrigger::Events {
                    filters: config.filters,
                },
                kind: ActionKind::Agent,
                task: json!({}),
                created_at: started_at,
                updated_at: started_at,
                enabled: true,
                configuration_revision: config.revision,
                event_activated_at: Some(config.activated_at),
                next_run_at: None,
                claimed: Some(started_at),
                run_visibility: RunVisibility::Unlisted,
                template_id: None,
                appearance: entity_kind::EntityAppearance::default(),
                suggestion_id: None,
                description: String::new(),
                sub_routine: None,
                automated_runs: config.automated_runs,
            },
        }))
    }
    async fn finalize(&self, run: FinalizeEventRun) -> Result<FinalizationResult, Report> {
        let mut state = self.0.lock().unwrap();
        if state.fail_finalize {
            return Err(rootcause::report!("bookkeeping unavailable"));
        }
        let Some(index) = state
            .started
            .iter()
            .position(|(p, t, _)| p.key() == run.key && *t == run.token)
        else {
            return Ok(FinalizationResult::StaleClaim);
        };
        state.started.remove(index);
        state.finished.push((run.key, run.execution.outcome));
        Ok(FinalizationResult::Finalized)
    }
    async fn cancel_pending(
        &self,
        key: EventRunKey,
        revision: ConfigurationRevision,
        reason: CancellationReason,
    ) -> Result<(), Report> {
        let mut state = self.0.lock().unwrap();
        if let Some(index) = state
            .pending
            .iter()
            .position(|p| p.key() == key && p.revision == revision)
        {
            state.pending.remove(index);
            state
                .finished
                .push((key, EventRunOutcome::Cancelled { reason }));
        }
        Ok(())
    }
    async fn skip_pending(
        &self,
        key: EventRunKey,
        revision: ConfigurationRevision,
        reason: CancellationReason,
        record: ActionExecutionRecord,
    ) -> Result<(), Report> {
        let mut state = self.0.lock().unwrap();
        if let Some(index) = state
            .pending
            .iter()
            .position(|p| p.key() == key && p.revision == revision)
        {
            state.pending.remove(index);
            state
                .finished
                .push((key, EventRunOutcome::Cancelled { reason }));
            state.history.push(record);
        }
        Ok(())
    }
    async fn reconcile(&self, now: DateTime<Utc>, limit: PageSize) -> Result<u16, Report> {
        let mut state = self.0.lock().unwrap();
        let mut count = 0;
        while count < limit.get() {
            let Some(index) = state
                .started
                .iter()
                .position(|(_, _, deadline)| *deadline <= now)
            else {
                break;
            };
            let (pending, _, _) = state.started.remove(index);
            state
                .finished
                .push((pending.key(), EventRunOutcome::Interrupted));
            count += 1;
        }
        Ok(count)
    }
}

#[derive(Default)]
pub struct Executor {
    pub calls: Mutex<Vec<EventRunKey>>,
    /// The claim each run executed under, which is its id.
    pub tokens: Mutex<Vec<ClaimToken>>,
    pub outcomes: Mutex<VecDeque<EventRunOutcome>>,
}
impl EventExecutor for Executor {
    async fn execute(
        &self,
        run: &ClaimedEventRun,
        _: impl Future<Output = ()> + Send,
    ) -> EventExecutionResult {
        self.calls.lock().unwrap().push(run.run.pending.key());
        self.tokens.lock().unwrap().push(run.token);
        assert!(run.run.access.authorizes(&user(), &run.run.pending.event));
        EventExecutionResult {
            outcome: self
                .outcomes
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or(EventRunOutcome::Succeeded),
            record: None,
        }
    }
}

/// Scripted condition answers; met when the script runs out.
#[derive(Default)]
pub struct Conditions {
    pub verdicts: Mutex<VecDeque<Result<ConditionVerdict, ConditionError>>>,
    pub calls: Mutex<Vec<Vec<jev_classifier_core::YesNoQuestion>>>,
    /// What each check's AI was recorded against.
    pub usages: Mutex<Vec<ai_usage_core::RoutineUsage>>,
}
impl EventConditionCheck for Conditions {
    async fn check(
        &self,
        owner: &MacroUserIdStr<'static>,
        run: &AuthorizedEventRun,
        conditions: &[jev_classifier_core::YesNoQuestion],
        usage: ai_usage_core::RoutineUsage,
    ) -> Result<ConditionVerdict, ConditionError> {
        assert!(run.access.authorizes(owner, &run.pending.event));
        self.calls.lock().unwrap().push(conditions.to_vec());
        self.usages.lock().unwrap().push(usage);
        self.verdicts
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or(Ok(ConditionVerdict::Met(
                jev_classifier_core::Probability::new(1.0).unwrap(),
            )))
    }
}

pub fn setup() -> (Arc<Repo>, Arc<Access>, Arc<Executor>, PendingEventRun) {
    let config = configuration();
    let pending = pending(&config);
    let repo = Arc::new(Repo::default());
    repo.0.lock().unwrap().configurations.push(config);
    repo.0.lock().unwrap().pending.push(pending.clone());
    (repo, Arc::default(), Arc::default(), pending)
}

/// A rollout answering the same for every owner, or failing to load.
#[derive(Clone, Copy)]
pub struct Rollout(pub Option<bool>);

pub const ROLLED_OUT: Rollout = Rollout(Some(true));

/// Event routines rolled out, `email.labeled` not yet.
#[derive(Clone, Copy)]
pub struct EmailLabelsOff;

impl crate::event_rollout::EventRoutineRollout for EmailLabelsOff {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn email_labels_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }

    async fn task_dates_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn sub_routines_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }
}

/// Event routines rolled out, `task.due` and `task.starting` not yet.
#[derive(Clone, Copy)]
pub struct TaskDatesOff;

impl crate::event_rollout::EventRoutineRollout for TaskDatesOff {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn email_labels_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn task_dates_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }

    async fn sub_routines_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }
}

impl crate::event_rollout::EventRoutineRollout for Rollout {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        self.0
            .ok_or_else(|| rootcause::report!("flags unavailable"))
    }

    async fn email_labels_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        self.enabled_for(user).await
    }

    async fn task_dates_enabled_for(&self, user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        self.enabled_for(user).await
    }

    /// Sub-routines are their own rollout: on here whatever event routines
    /// are, so tests of other gates can define them ([`SubRoutinesOff`]).
    async fn sub_routines_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }
}

/// Every rollout but sub-routines'.
#[derive(Clone, Copy)]
pub struct SubRoutinesOff;

impl crate::event_rollout::EventRoutineRollout for SubRoutinesOff {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn email_labels_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn task_dates_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(true)
    }

    async fn sub_routines_enabled_for(&self, _user: &MacroUserIdStr<'_>) -> Result<bool, Report> {
        Ok(false)
    }
}
