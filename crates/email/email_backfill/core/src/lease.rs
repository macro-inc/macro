//! Initialization leases and atomic completion: what the store reports when a
//! fenced write is refused, and what that refusal means for the caller.

use email_types::service::backfill::BackfillJobStatus;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Result of attempting to claim one email-backfill initialization lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitLeaseClaim {
    /// This caller owns the returned lease token.
    Claimed(Uuid),
    /// Initialization already reached a later durable state.
    Complete,
    /// Another worker currently owns initialization.
    Busy,
    /// The requested backfill job does not exist.
    NotFound,
}

/// Result of attempting to renew an email-backfill initialization lease.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitLeaseRenewal {
    /// The lease was extended.
    Renewed,
    /// Initialization already reached a later durable state.
    Complete,
    /// The lease is no longer owned by this worker.
    Lost,
    /// The requested backfill job does not exist.
    NotFound,
}

/// Result of attempting to atomically complete an email backfill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackfillCompletion {
    /// This caller completed the active job and published its completion effects.
    Completed,
    /// The job had already reached a terminal state.
    AlreadyTerminal,
    /// The job is active, but this caller does not hold the required lease.
    LeaseLost,
    /// The requested backfill job does not exist.
    NotFound,
}

/// The stored facts that say whether initialization can still be leased.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JobInitState {
    /// The job's stored status.
    pub status: BackfillJobStatus,
    /// Whether initialization was already published.
    pub initialized: bool,
}

impl JobInitState {
    /// Initialization reached a later durable state: published, or the job left `Init`.
    fn is_past_init(self) -> bool {
        self.initialized || self.status != BackfillJobStatus::Init
    }
}

/// What the store saw when it tried to claim initialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitLeaseAttempt {
    /// The fenced claim succeeded with this token.
    Claimed(Uuid),
    /// The fenced claim was refused; the job as read afterwards, if it exists.
    Refused(Option<JobInitState>),
}

impl From<InitLeaseAttempt> for InitLeaseClaim {
    fn from(attempt: InitLeaseAttempt) -> Self {
        match attempt {
            InitLeaseAttempt::Claimed(token) => InitLeaseClaim::Claimed(token),
            InitLeaseAttempt::Refused(Some(state)) if state.is_past_init() => {
                InitLeaseClaim::Complete
            }
            InitLeaseAttempt::Refused(Some(_)) => InitLeaseClaim::Busy,
            InitLeaseAttempt::Refused(None) => InitLeaseClaim::NotFound,
        }
    }
}

/// What the store saw when it tried to renew initialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitRenewalAttempt {
    /// The fenced renewal extended the lease.
    Renewed,
    /// The fenced renewal was refused; the job as read afterwards, if it exists.
    Refused(Option<JobInitState>),
}

impl From<InitRenewalAttempt> for InitLeaseRenewal {
    fn from(attempt: InitRenewalAttempt) -> Self {
        match attempt {
            InitRenewalAttempt::Renewed => InitLeaseRenewal::Renewed,
            InitRenewalAttempt::Refused(Some(state)) if state.is_past_init() => {
                InitLeaseRenewal::Complete
            }
            InitRenewalAttempt::Refused(Some(_)) => InitLeaseRenewal::Lost,
            InitRenewalAttempt::Refused(None) => InitLeaseRenewal::NotFound,
        }
    }
}

/// What the store saw when it tried to complete a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompletionAttempt {
    /// The job completed and its completion outbox row was written.
    Completed,
    /// The fenced completion was refused; the job's status in the same
    /// transaction, if it exists.
    Refused(Option<BackfillJobStatus>),
}

impl From<CompletionAttempt> for BackfillCompletion {
    fn from(attempt: CompletionAttempt) -> Self {
        match attempt {
            CompletionAttempt::Completed => BackfillCompletion::Completed,
            CompletionAttempt::Refused(Some(
                BackfillJobStatus::Complete
                | BackfillJobStatus::Failed
                | BackfillJobStatus::Cancelled,
            )) => BackfillCompletion::AlreadyTerminal,
            CompletionAttempt::Refused(Some(
                BackfillJobStatus::Init | BackfillJobStatus::InProgress,
            )) => BackfillCompletion::LeaseLost,
            CompletionAttempt::Refused(None) => BackfillCompletion::NotFound,
        }
    }
}
