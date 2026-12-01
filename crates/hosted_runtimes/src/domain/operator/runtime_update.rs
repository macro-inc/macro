//! Drive one leased runtime update without sharing credentials with CI.

use chrono::Duration;

use super::{ComputerOperator, internal};
use crate::domain::agent::ComputerAgents;
use crate::domain::lifecycle::Phase;
use crate::domain::models::ComputerRecord;
use crate::domain::moves::ComputerMoves;
use crate::domain::ports::{
    ComputerRepo, Fleets, Harnesses, OvercommitRepo, RuntimeUpdateFailedNotice,
    RuntimeUpdateFailure, RuntimeUpdateNotices, SetupNotices,
};
use crate::domain::release_rollout::{RolloutAttempt, RolloutBatch, exclusion};
use crate::domain::runtime_update::{
    GuestRuntimeUpdate, RuntimeUpdate, RuntimeUpdateOutcome, RuntimeUpdateProgress, RuntimeUpdates,
};
use crate::domain::service::{Clock, ComputerError};

/// The guest's systemd operation plus recovery fits inside this bound.
const ATTEMPT: std::time::Duration = std::time::Duration::from_secs(20 * 60);
const LEASE: Duration = Duration::minutes(21);

impl<Repo, Machines, Registry, Time, SetupNotifier>
    ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo + ComputerAgents + OvercommitRepo + ComputerMoves + RuntimeUpdates,
    Machines: Fleets,
    Machines::Fleet: GuestRuntimeUpdate,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices + RuntimeUpdateNotices,
{
    /// Advance one recorded request: the CLI's, or a release rollout's.
    #[tracing::instrument(name = "computer.runtime_update.pass", skip_all, err)]
    pub async fn advance_runtime_update(&self) -> Result<(), ComputerError> {
        let hosts = self.driven_hosts().await?;
        if hosts.is_empty() {
            return Ok(());
        }
        let holder = uuid::Uuid::new_v4();
        // Start before the claim so even query latency consumes the attempt.
        let attempt_deadline = tokio::time::Instant::now() + ATTEMPT;
        let Some(request) = self
            .repo
            .claim_runtime_update(holder, LEASE, &hosts)
            .await
            .map_err(internal)?
        else {
            return Ok(());
        };
        let remaining = (request.deadline - self.clock.now())
            .to_std()
            .unwrap_or_default();

        let Some(record) = self.repo.get(request.computer).await.map_err(internal)? else {
            // The computer's deletion also deletes the request.
            return Ok(());
        };
        let running = record.healthy().filter(|computer| {
            matches!(computer.state.phase, Phase::Running) && computer.hibernated_at.is_none()
        });
        let asleep = running.is_none();
        let eligible = remaining >= ATTEMPT
            && request.bundle.valid()
            && self
                .repo
                .agent_of(request.computer)
                .await
                .map_err(internal)?
                .is_some();
        let (outcome, from_version, deferred) = if let Some(computer) = running.filter(|_| eligible)
        {
            let fleet = self.fleet_for(computer.host).await?;
            if attempt_deadline.saturating_duration_since(tokio::time::Instant::now())
                < ATTEMPT - std::time::Duration::from_secs(60)
                || request.deadline - self.clock.now() < Duration::minutes(20)
            {
                return Ok(());
            }
            // A lost connection does not establish the outcome. The lease
            // holds the computer through recovery, then a retry is safe.
            let (progress, mut reported) = tokio::sync::mpsc::unbounded_channel();
            let update = tokio::time::timeout_at(
                attempt_deadline,
                fleet.update_guest_runtime(request.computer, request.id, &request.bundle, progress),
            );
            // Stamp each step as it happens: the restarted agent's online
            // report can arrive before the update finishes. The stamps share
            // the attempt's deadline, so a stalled write can't hold the result.
            let stamps = tokio::time::timeout_at(attempt_deadline, async {
                while let Some(step) = reported.recv().await {
                    self.stamp_runtime_update(holder, &request, &step).await;
                }
            });
            let (report, _) = tokio::join!(update, stamps);
            let report = report.map_err(internal)?.map_err(internal)?;
            (report.outcome, report.from_version, false)
        } else {
            if request.attempted {
                // The deadline stops new attempts. Let guest recovery finish
                // before releasing anything except the image recovery path.
                let settled = tokio::time::timeout_at(
                    attempt_deadline
                        .min(tokio::time::Instant::now() + std::time::Duration::from_secs(30)),
                    async {
                        let host = match record {
                            ComputerRecord::Healthy(computer) => Some(computer.host),
                            ComputerRecord::NeedsAttention { host_id, .. } => host_id,
                        }
                        .ok_or_else(|| {
                            ComputerError::Internal(rootcause::report!(
                                "cannot verify runtime update settlement without a host"
                            ))
                        })?;
                        let fleet = self.fleet_for(host).await?;
                        fleet
                            .runtime_update_settled(request.computer)
                            .await
                            .map_err(internal)
                    },
                )
                .await
                .map_err(internal)
                .and_then(|result| result);
                if let Err(error) = settled {
                    if self.clock.now() < request.deadline {
                        return Err(error);
                    }
                    if self
                        .repo
                        .defer_runtime_update_settlement(holder, request.id)
                        .await
                        .map_err(internal)?
                    {
                        tracing::warn!(update_id = %request.id, computer_id = %request.computer, "runtime update requires operator image recovery");
                        self.tell_inviter(&request, RuntimeUpdateFailure::Held)
                            .await;
                    }
                    return Ok(());
                }
            }
            let outcome = if remaining < ATTEMPT {
                RuntimeUpdateOutcome::Expired
            } else {
                RuntimeUpdateOutcome::Refused
            };
            // Refused only because the computer was not running: no try of
            // the guest, which a release rollout defers rather than counts.
            let deferred = outcome == RuntimeUpdateOutcome::Refused && asleep;
            (outcome, None, deferred)
        };

        let finished = if deferred {
            self.repo.defer_runtime_update(holder, request.id).await
        } else {
            self.repo
                .finish_runtime_update(holder, request.id, outcome)
                .await
        }
        .map_err(internal)?;
        if finished {
            tracing::info!(
                update_id = %request.id,
                computer_id = %request.computer,
                from_version = from_version.as_deref(),
                to_version = %request.bundle.version,
                outcome = outcome.as_ref(),
                deferred,
                "runtime update completed"
            );
            if let Some(rollout) = &request.rollout {
                self.log_exclusion(&request, rollout, outcome).await;
            }
            let failure = match outcome {
                RuntimeUpdateOutcome::RolledBack => Some(RuntimeUpdateFailure::RolledBack),
                RuntimeUpdateOutcome::RollbackFailed => Some(RuntimeUpdateFailure::RollbackFailed),
                RuntimeUpdateOutcome::NeedsOperator => Some(RuntimeUpdateFailure::Held),
                RuntimeUpdateOutcome::Applied
                | RuntimeUpdateOutcome::Refused
                | RuntimeUpdateOutcome::Expired
                | RuntimeUpdateOutcome::NeedsMigration
                | RuntimeUpdateOutcome::Busy
                | RuntimeUpdateOutcome::Incompatible => None,
            };
            if let Some(failure) = failure {
                self.tell_inviter(&request, failure).await;
            }
        }
        Ok(())
    }

    /// Tell the agent's inviter, once per update, that a release rollout's
    /// update needs them to know. Only a rollout's updates: the CLI's are an
    /// operator's own. Best effort: a notice that can't be read or sent is
    /// logged and never changes the outcome.
    #[tracing::instrument(name = "computer.runtime_update.failure_notice", skip_all, fields(update_id = %request.id, computer_id = %request.computer, failure = ?failure))]
    async fn tell_inviter(&self, request: &RuntimeUpdate, failure: RuntimeUpdateFailure) {
        let Some(rollout) = &request.rollout else {
            return;
        };
        let agent = match self.repo.agent_of(request.computer).await {
            Ok(Some(agent)) => agent,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = ?error, "runtime update failure notice could not read the agent");
                return;
            }
        };
        let notice = RuntimeUpdateFailedNotice {
            update_id: request.id,
            computer_id: request.computer,
            agent,
            version: rollout.version.clone(),
            failure,
        };
        if let Err(error) = RuntimeUpdateNotices::send(&self.notices, notice).await {
            tracing::warn!(error = ?error, "runtime update failure notice could not be sent");
        }
    }

    /// Log once, as the outcome that does it is published, when a rollout's
    /// update leaves its computer skipped for the release.
    async fn log_exclusion(
        &self,
        request: &RuntimeUpdate,
        rollout: &RolloutBatch,
        outcome: RuntimeUpdateOutcome,
    ) {
        if !matches!(
            outcome,
            RuntimeUpdateOutcome::Refused | RuntimeUpdateOutcome::Incompatible
        ) {
            return;
        }
        let attempts = match self
            .repo
            .computer_rollout_attempts(&rollout.channel, &rollout.version, request.computer)
            .await
        {
            Ok(attempts) => attempts,
            Err(error) => {
                tracing::warn!(update_id = %request.id, error = ?error, "runtime update exclusion could not be read");
                return;
            }
        };
        let mut own: Vec<&RolloutAttempt> = attempts.iter().collect();
        own.sort_by_key(|attempt| attempt.id);
        if let Some(exclusion) = exclusion(&own) {
            tracing::warn!(
                computer_id = %request.computer,
                channel = %rollout.channel,
                version = %rollout.version,
                reason = exclusion.as_ref(),
                "release rollout skips a computer for this release"
            );
        }
    }

    /// Best effort: a stamp that cannot be written loses only timing.
    async fn stamp_runtime_update(
        &self,
        holder: uuid::Uuid,
        request: &RuntimeUpdate,
        step: &RuntimeUpdateProgress,
    ) {
        match self
            .repo
            .record_runtime_update_progress(holder, request.id, step, self.clock.now())
            .await
        {
            Ok(true) => {}
            Ok(false) => tracing::warn!(
                update_id = %request.id,
                computer_id = %request.computer,
                ?step,
                "runtime update lease lost before its progress was stamped"
            ),
            Err(error) => tracing::warn!(
                update_id = %request.id,
                computer_id = %request.computer,
                ?step,
                error = ?error,
                "runtime update progress could not be stamped"
            ),
        }
    }
}
