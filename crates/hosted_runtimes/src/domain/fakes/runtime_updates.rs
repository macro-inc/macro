//! [`RuntimeUpdates`] for [`FakeRepo`]: requests in memory, leased by one
//! holder at a time, with the Postgres adapter's stamp rules.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use super::{FakeError, FakeRepo, now};
use crate::domain::ids::{ComputerId, HostId};
use crate::domain::release_channel::ChannelName;
use crate::domain::release_rollout::{RolloutAttempt, RolloutBatch, RolloutScope, RolloutStart};
use crate::domain::runtime_update::{
    BACK_ONLINE_WINDOW, RuntimeBundle, RuntimeRefusal, RuntimeUpdate, RuntimeUpdateAbandoned,
    RuntimeUpdateDowntime, RuntimeUpdateHoldCleared, RuntimeUpdateOutcome, RuntimeUpdateProgress,
    RuntimeUpdateResult, RuntimeUpdates,
};

/// One stored request and its timing stamps.
#[derive(Clone)]
pub struct StoredRuntimeUpdate {
    /// Request id; newer requests have larger ids.
    pub id: Uuid,
    /// The computer it updates.
    pub computer: ComputerId,
    /// The bundle it installs.
    pub bundle: RuntimeBundle,
    /// Upper bound on retries.
    pub deadline: DateTime<Utc>,
    /// The lease's holder, if claimed.
    pub lease_holder: Option<Uuid>,
    /// The terminal outcome.
    pub outcome: Option<RuntimeUpdateOutcome>,
    /// Why the guest refused it.
    pub refusal: Option<RuntimeRefusal>,
    /// The runtime it replaced.
    pub from_version: Option<String>,
    /// When the fence went up.
    pub fenced_at: Option<DateTime<Utc>>,
    /// When the agent's restart began.
    pub restarted_at: Option<DateTime<Utc>>,
    /// When the agent reported online again.
    pub back_online_at: Option<DateTime<Utc>>,
    /// The rollout that started it, if one did.
    pub rollout: Option<RolloutBatch>,
    /// When it reached its outcome.
    pub finished_at: Option<DateTime<Utc>>,
    /// Refused because its computer was not running at the claim.
    pub deferred: bool,
    /// A `needs_operator` hold an image upgrade or an operator cleared.
    pub cleared: bool,
    /// Its rollout's channel paused or moved on since it was queued, as
    /// storage reports it at the claim.
    pub halted: bool,
    /// An earlier lease may have run it on the guest: the claim says so.
    pub attempted: bool,
    /// It had finished when its computer's image last changed.
    pub before_image: bool,
}

impl StoredRuntimeUpdate {
    /// A pending, unclaimed request due 65 minutes after [`now`].
    pub fn pending(id: Uuid, computer: ComputerId, bundle: RuntimeBundle) -> Self {
        Self {
            id,
            computer,
            bundle,
            deadline: now() + Duration::minutes(65),
            lease_holder: None,
            outcome: None,
            refusal: None,
            from_version: None,
            fenced_at: None,
            restarted_at: None,
            back_online_at: None,
            rollout: None,
            finished_at: None,
            deferred: false,
            cleared: false,
            halted: false,
            attempted: false,
            before_image: false,
        }
    }
}

impl StoredRuntimeUpdate {
    /// Holds its computer, as Postgres's unique index on unsettled rows:
    /// while it runs, or while a `needs_operator` hold is not cleared.
    fn holds(&self) -> bool {
        match self.outcome {
            None => true,
            Some(RuntimeUpdateOutcome::NeedsOperator) => !self.cleared,
            Some(_) => false,
        }
    }
}

impl FakeRepo {
    fn leased_runtime_update<Out>(
        &self,
        holder: Uuid,
        id: Uuid,
        change: impl FnOnce(&mut StoredRuntimeUpdate) -> Out,
    ) -> Option<Out> {
        let mut updates = self.runtime_updates.lock().unwrap();
        updates
            .iter_mut()
            .find(|update| {
                update.id == id && update.lease_holder == Some(holder) && update.outcome.is_none()
            })
            .map(change)
    }
}

impl RuntimeUpdates for FakeRepo {
    type Err = FakeError;

    async fn request_runtime_update(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
        _hosts: &[HostId],
    ) -> Result<Option<Uuid>, FakeError> {
        let mut updates = self.runtime_updates.lock().unwrap();
        if updates
            .iter()
            .any(|update| update.computer == computer && update.holds())
        {
            return Ok(None);
        }
        let id = Uuid::now_v7();
        updates.push(StoredRuntimeUpdate::pending(id, computer, bundle.clone()));
        Ok(Some(id))
    }

    /// As Postgres, except that it does not know the channel: it never
    /// refuses a paused channel or one that rolls another release, and it
    /// counts every computer the rollout holds against `through`. Nor does it
    /// know hosts: every computer is on a driven one.
    async fn request_rollout_updates(
        &self,
        scope: &RolloutScope,
        through: u32,
        max_in_flight: u32,
        starts: &[RolloutStart],
        _hosts: &[HostId],
    ) -> Result<Vec<ComputerId>, FakeError> {
        let mut updates = self.runtime_updates.lock().unwrap();
        let mut started = Vec::new();
        for start in starts {
            let of_rollout: Vec<&StoredRuntimeUpdate> = updates
                .iter()
                .filter(|update| {
                    update.rollout.as_ref().is_some_and(|tagged| {
                        tagged.channel == scope.channel && tagged.version == scope.version
                    })
                })
                .collect();
            let in_flight = of_rollout
                .iter()
                .filter(|update| update.outcome.is_none())
                .count();
            if in_flight >= usize::try_from(max_in_flight).unwrap_or(usize::MAX) {
                break;
            }
            let mut computers: Vec<ComputerId> =
                of_rollout.iter().map(|update| update.computer).collect();
            computers.sort_by_key(|id| id.as_uuid());
            computers.dedup();
            let new = !computers.contains(&start.computer);
            let full = computers.len() >= usize::try_from(through).unwrap_or(usize::MAX);
            let unsettled = updates
                .iter()
                .any(|update| update.computer == start.computer && update.holds());
            // As Postgres: a start planned from another newest attempt is stale.
            let newest = of_rollout
                .iter()
                .filter(|update| update.computer == start.computer)
                .map(|update| update.id)
                .max();
            if newest != start.after || (new && full) || unsettled || !start.bundle.well_formed() {
                continue;
            }
            let mut update =
                StoredRuntimeUpdate::pending(Uuid::now_v7(), start.computer, start.bundle.clone());
            update.rollout = Some(RolloutBatch {
                channel: scope.channel.clone(),
                version: scope.version.clone(),
                batch: start.batch,
            });
            updates.push(update);
            started.push(start.computer);
        }
        Ok(started)
    }

    async fn rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
    ) -> Result<Vec<RolloutAttempt>, FakeError> {
        let updates = self.runtime_updates.lock().unwrap();
        let superseded = |update: &StoredRuntimeUpdate| {
            updates.iter().any(|later| {
                later.computer == update.computer
                    && later.id > update.id
                    && later.outcome == Some(RuntimeUpdateOutcome::Applied)
            })
        };
        let mut attempts: Vec<RolloutAttempt> = updates
            .iter()
            .filter_map(|update| {
                let rollout = update.rollout.as_ref()?;
                (rollout.channel == *channel && rollout.version == *version).then_some(
                    RolloutAttempt {
                        id: update.id,
                        computer: update.computer,
                        batch: rollout.batch,
                        outcome: update.outcome,
                        finished_at: update.finished_at,
                        fenced_at: update.fenced_at,
                        back_online_at: update.back_online_at,
                        deferred: update.deferred,
                        superseded: superseded(update),
                        before_image: update.before_image,
                    },
                )
            })
            .collect();
        attempts.sort_by_key(|attempt| attempt.id);
        Ok(attempts)
    }

    async fn computer_rollout_attempts(
        &self,
        channel: &ChannelName,
        version: &semver::Version,
        computer: ComputerId,
    ) -> Result<Vec<RolloutAttempt>, FakeError> {
        let mut attempts = self.rollout_attempts(channel, version).await?;
        attempts.retain(|attempt| attempt.computer == computer);
        Ok(attempts)
    }

    async fn runtime_update_outcome(
        &self,
        id: Uuid,
    ) -> Result<Option<RuntimeUpdateResult>, FakeError> {
        let updates = self.runtime_updates.lock().unwrap();
        let update = updates
            .iter()
            .find(|update| update.id == id)
            .ok_or(FakeError::Storage)?;
        Ok(update.outcome.map(|outcome| RuntimeUpdateResult {
            outcome,
            refusal: update.refusal,
        }))
    }

    async fn claim_runtime_update(
        &self,
        holder: Uuid,
        _lease: Duration,
        _hosts: &[HostId],
    ) -> Result<Option<RuntimeUpdate>, FakeError> {
        let mut updates = self.runtime_updates.lock().unwrap();
        let Some(update) = updates
            .iter_mut()
            .find(|update| update.outcome.is_none() && update.lease_holder.is_none())
        else {
            return Ok(None);
        };
        update.lease_holder = Some(holder);
        Ok(Some(RuntimeUpdate {
            id: update.id,
            computer: update.computer,
            bundle: update.bundle.clone(),
            deadline: update.deadline,
            attempted: update.attempted,
            rollout: update.rollout.clone(),
            halted: update.halted,
        }))
    }

    async fn defer_runtime_update_settlement(
        &self,
        _holder: Uuid,
        _id: Uuid,
    ) -> Result<bool, FakeError> {
        Ok(false)
    }

    async fn record_runtime_update_progress(
        &self,
        holder: Uuid,
        id: Uuid,
        progress: &RuntimeUpdateProgress,
        at: DateTime<Utc>,
    ) -> Result<bool, FakeError> {
        if self
            .fail_runtime_update_stamps
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(FakeError::Storage);
        }
        let stamped = self
            .leased_runtime_update(holder, id, |update| match progress {
                RuntimeUpdateProgress::Replacing { from: version } => {
                    update.from_version = Some(version.clone());
                }
                RuntimeUpdateProgress::Fenced {} => {
                    update.fenced_at = Some(at);
                    update.restarted_at = None;
                    update.back_online_at = None;
                }
                RuntimeUpdateProgress::Restarted {} => {
                    update.restarted_at = Some(at);
                    update.back_online_at = None;
                }
            })
            .is_some();
        self.runtime_update_stamped.notify_one();
        Ok(stamped)
    }

    async fn runtime_update_back_online(
        &self,
        computer: ComputerId,
        at: DateTime<Utc>,
    ) -> Result<Option<RuntimeUpdateDowntime>, FakeError> {
        if self
            .fail_runtime_update_stamps
            .load(std::sync::atomic::Ordering::SeqCst)
        {
            return Err(FakeError::Storage);
        }
        let mut updates = self.runtime_updates.lock().unwrap();
        let Some(newest) = updates
            .iter_mut()
            .filter(|update| update.computer == computer)
            .max_by_key(|update| update.id)
        else {
            return Ok(None);
        };
        let Some(restarted_at) = newest
            .restarted_at
            .filter(|restarted| *restarted <= at && *restarted > at - BACK_ONLINE_WINDOW)
        else {
            return Ok(None);
        };
        if newest.back_online_at.is_some() {
            return Ok(None);
        }
        newest.back_online_at = Some(at);
        Ok(Some(RuntimeUpdateDowntime {
            id: newest.id,
            to_version: newest.bundle.version.clone(),
            from_version: newest.from_version.clone(),
            outcome: newest.outcome,
            fenced_at: newest.fenced_at,
            restarted_at,
            back_online_at: at,
        }))
    }

    async fn defer_runtime_update(&self, holder: Uuid, id: Uuid) -> Result<bool, FakeError> {
        Ok(self
            .leased_runtime_update(holder, id, |update| {
                update.outcome = Some(RuntimeUpdateOutcome::Refused);
                update.deferred = true;
                update.lease_holder = None;
                update.finished_at = Some(now());
            })
            .is_some())
    }

    async fn finish_runtime_update(
        &self,
        holder: Uuid,
        id: Uuid,
        result: RuntimeUpdateResult,
    ) -> Result<bool, FakeError> {
        Ok(self
            .leased_runtime_update(holder, id, |update| {
                update.outcome = Some(result.outcome);
                update.refusal = result.refusal;
                update.lease_holder = None;
                update.finished_at = Some(now());
            })
            .is_some())
    }

    async fn clear_runtime_update_hold(
        &self,
        id: Uuid,
    ) -> Result<RuntimeUpdateHoldCleared, FakeError> {
        let mut updates = self.runtime_updates.lock().unwrap();
        let Some(update) = updates.iter_mut().find(|update| update.id == id) else {
            return Ok(RuntimeUpdateHoldCleared::NotFound);
        };
        if update.outcome != Some(RuntimeUpdateOutcome::NeedsOperator) {
            return Ok(RuntimeUpdateHoldCleared::NotHeld(update.outcome));
        }
        update.cleared = true;
        Ok(RuntimeUpdateHoldCleared::Cleared)
    }

    async fn abandon_runtime_update(&self, id: Uuid) -> Result<RuntimeUpdateAbandoned, FakeError> {
        let mut updates = self.runtime_updates.lock().unwrap();
        let Some(update) = updates.iter_mut().find(|update| update.id == id) else {
            return Ok(RuntimeUpdateAbandoned::NotFound);
        };
        match update.outcome {
            Some(RuntimeUpdateOutcome::Abandoned) => return Ok(RuntimeUpdateAbandoned::Abandoned),
            Some(outcome) => return Ok(RuntimeUpdateAbandoned::Settled(outcome)),
            None => {}
        }
        let started = update.fenced_at.is_some()
            || update.restarted_at.is_some()
            || update.back_online_at.is_some()
            || update.from_version.is_some();
        if started {
            return Ok(RuntimeUpdateAbandoned::Started);
        }
        let leased = update.lease_holder.is_some() || update.attempted;
        update.outcome = Some(RuntimeUpdateOutcome::Abandoned);
        update.lease_holder = None;
        update.finished_at = Some(now());
        let computer = update.computer;
        drop(updates);
        if leased {
            self.runtime_versions_forgotten
                .lock()
                .unwrap()
                .push(computer);
        }
        Ok(RuntimeUpdateAbandoned::Abandoned)
    }

    async fn forget_runtime_version(&self, holder: Uuid, id: Uuid) -> Result<bool, FakeError> {
        let Some(computer) = self.leased_runtime_update(holder, id, |update| update.computer)
        else {
            return Ok(false);
        };
        self.runtime_versions_forgotten
            .lock()
            .unwrap()
            .push(computer);
        Ok(true)
    }
}
