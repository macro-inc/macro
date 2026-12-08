//! Normalize once, then durably admit each eligible user-owned action.

use std::sync::Arc;

use super::*;
use crate::cascade::{
    AutomatedRunBudget, BlockReason, CascadeAdmission, CascadeLimits, CascadeVerdict, CascadeVia,
    EventCause, judge,
};

#[cfg(test)]
mod test;

/// Keyset paging bounds memory without truncating an event's fan-out. A failed
/// page or access lookup leaves intake unacknowledged; redelivery deduplicates
/// any earlier inserts.
pub struct EventAdmissionService<R, A, D> {
    repository: Arc<R>,
    access: Arc<A>,
    delegates: Arc<D>,
    page_size: PageSize,
    limits: CascadeLimits,
    sessions: Arc<dyn CorrelationCascades>,
    observer: Arc<dyn crate::ports::RoutineRunObserver>,
}

impl<R, A, D> EventAdmissionService<R, A, D> {
    pub fn new(repository: Arc<R>, access: Arc<A>, delegates: Arc<D>, page_size: PageSize) -> Self {
        Self {
            repository,
            access,
            delegates,
            page_size,
            limits: CascadeLimits::DEFAULT,
            sessions: Arc::new(UnknownCorrelations),
            observer: Arc::new(()),
        }
    }

    /// Replace the cascade limits (tests use small ones).
    #[must_use]
    pub fn with_limits(mut self, limits: CascadeLimits) -> Self {
        self.limits = limits;
        self
    }

    /// Replace only the automated run budget (tests use a small one).
    #[must_use]
    pub fn with_automated_budget(mut self, budget: AutomatedRunBudget) -> Self {
        self.limits.automated = budget;
        self
    }

    /// Tell `observer` about refusals their owners should hear of.
    #[must_use]
    pub fn with_observer(mut self, observer: Arc<dyn crate::ports::RoutineRunObserver>) -> Self {
        self.observer = observer;
        self
    }

    /// Resolve an agent's unstamped change to its session's cascade through
    /// `sessions`. Without it, such a change never starts its owner's
    /// routines, as before cascades.
    #[must_use]
    pub fn with_session_cascades(mut self, sessions: Arc<dyn CorrelationCascades>) -> Self {
        self.sessions = sessions;
        self
    }
}

/// What a code-mode invocation's agent session says about the work it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionCause {
    /// The invocation or its session is not known.
    Unknown,
    /// No routine run opened the session: a person asked their agent.
    Person,
    /// A routine run's work, by its stored cascade.
    Run(agent_attribution::Cascade),
}

/// Resolves a code-mode invocation to its agent session's stored cascade.
/// `async_trait` keeps it object-safe, so the service holds it as
/// `Arc<dyn CorrelationCascades>`.
#[async_trait::async_trait]
pub trait CorrelationCascades: Send + Sync + 'static {
    /// What the session of invocation `correlation` says caused its work.
    async fn session_cause(&self, correlation: Uuid) -> Result<SessionCause, Report>;
}

/// Knows no invocation: an agent's unstamped change for a routine's owner
/// stays an own write.
struct UnknownCorrelations;

#[async_trait::async_trait]
impl CorrelationCascades for UnknownCorrelations {
    async fn session_cause(&self, _: Uuid) -> Result<SessionCause, Report> {
        Ok(SessionCause::Unknown)
    }
}

/// Who an event is for. A received email is also for whoever its inbox is
/// delegated to, read once per event and only when a candidate's owner isn't
/// the inbox's.
struct Audience<'a> {
    incoming: &'a IncomingEvent,
    delegates: Option<Vec<MacroUserIdStr<'static>>>,
    /// The event's cause, classified once.
    cause: EventCause,
    /// The event's invocation resolved to its session, read once per event
    /// and only for a candidate whose owner its agent acted for.
    session: Option<SessionCause>,
}

impl<'a> Audience<'a> {
    fn new(incoming: &'a IncomingEvent) -> Self {
        Self {
            incoming,
            delegates: None,
            cause: incoming.cause(),
            session: None,
        }
    }

    /// The event's cause for a routine of `owner`: an agent's unstamped
    /// change for `owner` made in a code-mode invocation is its session's
    /// (a routine run's, or a person's request). `None` when it stays an
    /// agent's change for the owner that names no run: an own write, as
    /// before cascades.
    async fn cause_for(
        &mut self,
        owner: &MacroUserIdStr<'static>,
        sessions: &dyn CorrelationCascades,
    ) -> Result<Option<EventCause>, Report> {
        let EventCause::Automated { correlation } = self.cause else {
            return Ok(Some(self.cause.clone()));
        };
        if self.incoming.agent_acting_for() != Some(owner.as_ref()) {
            return Ok(Some(self.cause.clone()));
        }
        let Some(correlation) = correlation else {
            return Ok(None);
        };
        if self.session.is_none() {
            self.session = Some(sessions.session_cause(correlation).await?);
        }
        Ok(match self.session {
            Some(SessionCause::Run(cascade)) => Some(EventCause::Run(cascade)),
            // A person's request still pays the routine's automated run
            // budget: an agent's write never bypasses the hourly limit.
            Some(SessionCause::Person) => Some(self.cause.clone()),
            Some(SessionCause::Unknown) | None => None,
        })
    }

    async fn includes(
        &mut self,
        owner: &MacroUserIdStr<'static>,
        port: &impl InboxDelegates,
    ) -> Result<bool, Report> {
        if self.incoming.is_for_owner(owner) {
            return Ok(true);
        }
        let Some((inbox_owner, link_id)) = self.incoming.mail_inbox() else {
            return Ok(false);
        };
        if self.delegates.is_none() {
            self.delegates = Some(port.delegates(inbox_owner, link_id).await?);
        }
        Ok(self
            .delegates
            .as_ref()
            .is_some_and(|delegates| delegates.contains(owner)))
    }
}

/// What became of one candidate routine for an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CandidateOutcome {
    Admitted,
    /// Its filters don't take the event (another selector), or the event
    /// predates its activation.
    FilteredOut,
    /// Its filters would take the event but for the inboxes they pick.
    OutsideInboxes,
    /// Its own run made the change, or an agent working for its owner did.
    OwnWrite,
    /// An automated change, and the routine used its automated run budget.
    OverBudget,
    /// A cycle or a cascade limit refused it, with a record.
    Blocked(BlockReason),
    /// Disabled, not for its owner, not theirs to see, or already admitted.
    Skipped,
}

impl<R: EventRunRepository, A: CurrentOwnerAccess, D: InboxDelegates>
    EventAdmissionService<R, A, D>
{
    /// Admit `event` to one candidate if it is eligible now.
    async fn admit_candidate(
        &self,
        configuration: EventActionConfiguration,
        event: &EventReference,
        audience: &mut Audience<'_>,
    ) -> Result<CandidateOutcome, Report> {
        let pending = PendingEventRun {
            action_id: configuration.action_id,
            revision: configuration.revision,
            event: event.clone(),
            admitted_at: Utc::now(),
            traceparent: None,
        };
        let pending_key = pending.key();
        match configuration.check_pending(&pending) {
            Ok(()) => {}
            // The pending run is this configuration's own, so only its
            // filters can supersede it.
            Err(CancellationReason::Superseded) => {
                return Ok(
                    if configuration
                        .filters
                        .turn_away_only_for_inbox(event, configuration.activated_at)
                    {
                        CandidateOutcome::OutsideInboxes
                    } else {
                        CandidateOutcome::FilteredOut
                    },
                );
            }
            Err(_) => return Ok(CandidateOutcome::Skipped),
        }
        let Owner::User(owner) = &configuration.owner else {
            return Ok(CandidateOutcome::Skipped);
        };
        if !audience.includes(owner, self.delegates.as_ref()).await? {
            return Ok(CandidateOutcome::Skipped);
        }
        let action_id = configuration.action_id;
        let Some(cause) = audience.cause_for(owner, self.sessions.as_ref()).await? else {
            // An agent working for the owner, in no known session.
            return Ok(CandidateOutcome::OwnWrite);
        };
        let budget = self.limits.automated_for(configuration.automated_runs);
        if budget.is_none() && cause != EventCause::Root {
            // The routine takes only people's changes.
            return Ok(CandidateOutcome::FilteredOut);
        }
        let verdict = judge(&cause, action_id, &self.limits);
        if verdict == CascadeVerdict::OwnWrite {
            return Ok(CandidateOutcome::OwnWrite);
        }
        let Some(access) = self.access.authorize(owner, event).await? else {
            return Ok(CandidateOutcome::Skipped);
        };
        if AuthorizedEventRun::prepare(pending, &configuration, access).is_err() {
            return Ok(CandidateOutcome::Skipped);
        }
        let parent = match verdict {
            CascadeVerdict::Block(reason) => {
                return self
                    .refuse(
                        action_id,
                        reason,
                        cause.cascade().map(CascadeAdmission::of),
                        event,
                        None,
                    )
                    .await;
            }
            CascadeVerdict::Continue(admission) => Some(admission),
            CascadeVerdict::Root | CascadeVerdict::OwnWrite => None,
        };
        // A redelivered event this routine already took was counted when it
        // was admitted; `admit` below skips it. The count takes no lock, so
        // partitions admitting at once can overshoot the budget by one run
        // each: it caps a runaway, it isn't an exact quota.
        if cause != EventCause::Root
            && let Some(budget) = budget
            && !self.repository.is_admitted(pending_key).await?
        {
            let since = Utc::now() - budget.window;
            let recent = self
                .repository
                .recent_admissions(action_id, since, budget.runs)
                .await?;
            if recent >= budget.runs {
                self.refuse(
                    action_id,
                    BlockReason::AutomatedBudget,
                    parent,
                    event,
                    Some(u32::from(budget.runs)),
                )
                .await?;
                return Ok(CandidateOutcome::OverBudget);
            }
        }
        let admitted = self
            .repository
            .admit(
                action_id,
                configuration.revision,
                &configuration.filters.run_event(event),
                parent.map(|admission| CountedAdmission {
                    admission,
                    limits: self.limits,
                }),
            )
            .await?;
        if let AdmissionResult::Blocked(reason) = admitted {
            return self.refuse(action_id, reason, parent, event, None).await;
        }
        Ok(if admitted == AdmissionResult::Admitted {
            CandidateOutcome::Admitted
        } else {
            CandidateOutcome::Skipped
        })
    }

    /// Record a trigger a cycle or a limit kept from starting a run of
    /// `action_id`: the routine's history shows it, and the parent run's
    /// chain lists it. One structured warning per refusal, inside the
    /// admission span.
    async fn refuse(
        &self,
        action_id: Uuid,
        reason: BlockReason,
        parent: Option<CascadeAdmission>,
        event: &EventReference,
        limit: Option<u32>,
    ) -> Result<CandidateOutcome, Report> {
        let limit = limit.or_else(|| reason.limit(&self.limits, self.limits.automated.runs));
        tracing::warn!(
            reason = %reason,
            cascade.id = parent.map(|parent| parent.cascade_id.to_string()),
            cascade.depth = parent.map(|parent| parent.depth()),
            "a cascade limit kept a trigger from starting a routine"
        );
        let notice = self
            .repository
            .record_blocked(BlockedTrigger {
                action_id,
                reason,
                parent,
                via: CascadeVia::Event,
                event: Some(event.clone()),
                limit,
                at: Utc::now(),
            })
            .await?;
        if let Some(notice) = notice {
            self.observer.trigger_refused(notice);
        }
        Ok(match reason {
            BlockReason::AutomatedBudget => CandidateOutcome::OverBudget,
            reason => CandidateOutcome::Blocked(reason),
        })
    }
}

impl<R: EventRunRepository, A: CurrentOwnerAccess, D: InboxDelegates> EventIngestion
    for EventAdmissionService<R, A, D>
{
    // Counts only: an event's routines and owners are never span fields.
    // `filtered_out` counts every routine its filters turned away, and
    // `outside_inboxes` those of them only their picked inboxes did.
    // `own_writes` counts routines the event came from (their own run, or an
    // agent working for their owner) and `over_budget` those that used their
    // automated run budget (`AutomatedRunBudget`); `blocked_*` count the
    // routines a cycle or a cascade limit refused, with a record each.
    // `cascade.id`/`cascade.depth` are the event's chain (its first run's id,
    // not a routine's), `cascade.cause` how it was classed, and
    // `unstamped_automated` flags an agent's change that names no run. A failure
    // marks the span as an error without its report, which can carry payloads
    // or database values (the Kafka consumer withholds it for the same reason).
    #[tracing::instrument(
        name = "routine.admit_event",
        skip_all,
        fields(
            candidates = tracing::field::Empty,
            filtered_out = tracing::field::Empty,
            outside_inboxes = tracing::field::Empty,
            own_writes = tracing::field::Empty,
            over_budget = tracing::field::Empty,
            blocked_cycle = tracing::field::Empty,
            blocked_depth = tracing::field::Empty,
            blocked_fan_out = tracing::field::Empty,
            blocked_cascade_size = tracing::field::Empty,
            unstamped_automated = tracing::field::Empty,
            automated = tracing::field::Empty,
            cascade.id = tracing::field::Empty,
            cascade.depth = tracing::field::Empty,
            cascade.cause = tracing::field::Empty,
            inserted = tracing::field::Empty,
            otel.status_code = tracing::field::Empty,
        )
    )]
    async fn ingest(&self, incoming: &IncomingEvent) -> Result<EventIngestionResult, Report> {
        let admitted = self.admit(incoming).await;
        if admitted.is_err() {
            tracing::Span::current().record("otel.status_code", "ERROR");
        }
        admitted
    }
}

impl<R: EventRunRepository, A: CurrentOwnerAccess, D: InboxDelegates>
    EventAdmissionService<R, A, D>
{
    /// Admit `incoming` to every routine it is for, recording the counts on
    /// the current `routine.admit_event` span.
    async fn admit(&self, incoming: &IncomingEvent) -> Result<EventIngestionResult, Report> {
        let event = match incoming.normalize() {
            Ok(event) => event,
            Err(reason) => return Ok(EventIngestionResult::Rejected(reason)),
        };
        let mut audience = Audience::new(incoming);
        let mut after = None;
        let mut inserted = 0;
        let mut candidates_seen = 0_usize;
        let mut filtered_out = 0_usize;
        let mut outside_inboxes = 0_usize;
        let mut own_writes = 0_usize;
        let mut over_budget = 0_usize;
        let mut blocked = BlockedCounts::default();
        let span = tracing::Span::current();
        span.record("automated", incoming.automated());
        let cause = &audience.cause;
        span.record("cascade.cause", cause.kind());
        if let Some(cascade) = cause.cascade() {
            span.record("cascade.id", tracing::field::display(cascade.id));
            span.record("cascade.depth", cascade.depth());
        }
        // An agent's change that names no run: a producer path the stamp
        // missed shows up here.
        span.record(
            "unstamped_automated",
            matches!(cause, EventCause::Automated { correlation: None }),
        );
        loop {
            let candidates = self
                .repository
                .candidate_actions(&event, after, self.page_size)
                .await?;
            let Some(next_after) = candidates.next_after else {
                if !candidates.configurations.is_empty() {
                    return Err(rootcause::report!("event candidate page has no cursor"));
                }
                let span = tracing::Span::current();
                span.record("candidates", candidates_seen);
                span.record("filtered_out", filtered_out + outside_inboxes);
                span.record("outside_inboxes", outside_inboxes);
                span.record("own_writes", own_writes);
                span.record("over_budget", over_budget);
                span.record("blocked_cycle", blocked.cycle);
                span.record("blocked_depth", blocked.depth);
                span.record("blocked_fan_out", blocked.fan_out);
                span.record("blocked_cascade_size", blocked.cascade_size);
                span.record("inserted", inserted);
                return Ok(EventIngestionResult::Admitted { inserted });
            };
            if after.is_some_and(|id| next_after <= id) {
                return Err(rootcause::report!("event candidate cursor did not advance"));
            }
            for configuration in candidates.configurations {
                // Enforce forward progress even for a broken repository adapter.
                if after.is_some_and(|id| configuration.action_id <= id)
                    || configuration.action_id > next_after
                {
                    return Err(rootcause::report!("event candidate page is not ordered"));
                }
                after = Some(configuration.action_id);
                candidates_seen += 1;
                match self
                    .admit_candidate(configuration, &event, &mut audience)
                    .await?
                {
                    CandidateOutcome::Admitted => inserted += 1,
                    CandidateOutcome::FilteredOut => filtered_out += 1,
                    CandidateOutcome::OutsideInboxes => outside_inboxes += 1,
                    CandidateOutcome::OwnWrite => own_writes += 1,
                    CandidateOutcome::OverBudget => over_budget += 1,
                    CandidateOutcome::Blocked(reason) => blocked.count(reason),
                    CandidateOutcome::Skipped => {}
                }
            }
            after = Some(next_after);
        }
    }
}

/// Refusals by reason, for the admission span.
#[derive(Default)]
struct BlockedCounts {
    cycle: usize,
    depth: usize,
    fan_out: usize,
    cascade_size: usize,
}

impl BlockedCounts {
    fn count(&mut self, reason: BlockReason) {
        match reason {
            BlockReason::Cycle => self.cycle += 1,
            BlockReason::Depth => self.depth += 1,
            BlockReason::FanOut => self.fan_out += 1,
            BlockReason::CascadeSize => self.cascade_size += 1,
            // Counted as over_budget.
            BlockReason::AutomatedBudget => {}
        }
    }
}
