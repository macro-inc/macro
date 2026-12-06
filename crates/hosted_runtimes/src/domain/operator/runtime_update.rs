//! Drive one leased runtime update without sharing credentials with CI.

use chrono::Duration;

use super::{ComputerOperator, internal};
use crate::domain::agent::ComputerAgents;
use crate::domain::ids::ComputerId;
use crate::domain::lifecycle::Phase;
use crate::domain::moves::ComputerMoves;
use crate::domain::ports::{ComputerRepo, Fleets, Harnesses, OvercommitRepo, SetupNotices};
use crate::domain::release_rollout::{RolloutAttempt, RolloutBatch, exclusion};
use crate::domain::runtime_update::{
    BundleOrigin, GuestRuntimeUpdate, RuntimeBundle, RuntimeUpdate, RuntimeUpdateAbandoned,
    RuntimeUpdateAdmin, RuntimeUpdateHoldCleared, RuntimeUpdateOutcome, RuntimeUpdateProgress,
    RuntimeUpdateRequested, RuntimeUpdateResult, RuntimeUpdates,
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
    Machines: GuestRuntimeUpdate,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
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
        // A rollout's update that never reached its guest and whose
        // channel paused, moved on or lost the computer starts nothing:
        // deferred at once, however near its deadline. One a lease already
        // tried still settles below first.
        if request.halted && !request.attempted {
            let deferred = self
                .repo
                .defer_runtime_update(holder, request.id)
                .await
                .map_err(internal)?;
            if deferred {
                tracing::info!(
                    update_id = %request.id,
                    computer_id = %request.computer,
                    "runtime update deferred: its rollout no longer covers the computer"
                );
            }
            return Ok(());
        }
        // An earlier lease may have reached the guest and swapped its
        // runtime before its outcome was lost: what the computer runs is
        // unknown until this lease's outcome says, so the release recorded
        // before is forgotten (a rollout rolls its release to it again,
        // which a guest already on it answers at once).
        if request.attempted {
            self.repo
                .forget_runtime_version(holder, request.id)
                .await
                .map_err(internal)?;
        }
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
        // The origin the computer's updater accepts: the one its enrollment
        // named, which this deployment resolves the same way.
        let origin = self
            .deployment
            .deployment()
            .map_err(internal)?
            .runtime_bucket_url
            .and_then(|url| BundleOrigin::new(url).ok());
        let from_origin = origin.is_some_and(|origin| request.bundle.valid(&origin));
        if !from_origin {
            tracing::warn!(
                computer_id = %request.computer,
                "a runtime update's bundle is not from this deployment's runtime bucket"
            );
        }
        // A rollout's update whose channel paused or moved on starts
        // nothing; it is deferred below like one whose computer slept.
        let eligible = !request.halted
            && remaining >= ATTEMPT
            && from_origin
            && self
                .repo
                .agent_of(request.computer)
                .await
                .map_err(internal)?
                .is_some();
        let (result, from_version, deferred) = if running.is_some() && eligible {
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
                self.fleet.update_guest_runtime(
                    request.computer,
                    request.id,
                    &request.bundle,
                    progress,
                ),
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
            (report.result, report.from_version, false)
        } else {
            if request.attempted {
                // The deadline stops new attempts. Let guest recovery finish
                // before releasing anything except the image recovery path.
                let settled = tokio::time::timeout_at(
                    attempt_deadline
                        .min(tokio::time::Instant::now() + std::time::Duration::from_secs(30)),
                    async {
                        self.fleet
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
                    }
                    return Ok(());
                }
            }
            let outcome = if remaining < ATTEMPT {
                RuntimeUpdateOutcome::Expired
            } else {
                RuntimeUpdateOutcome::Refused
            };
            // Refused only because the computer was not running, or because
            // its channel paused or moved on: no try of the guest, which a
            // release rollout defers rather than counts.
            let deferred = outcome == RuntimeUpdateOutcome::Refused && (asleep || request.halted);
            (outcome.into(), None, deferred)
        };

        let finished = if deferred {
            self.repo.defer_runtime_update(holder, request.id).await
        } else {
            self.repo
                .finish_runtime_update(holder, request.id, result)
                .await
        }
        .map_err(internal)?;
        let outcome = result.outcome;
        if finished {
            tracing::info!(
                update_id = %request.id,
                computer_id = %request.computer,
                from_version = from_version.as_deref(),
                to_version = %request.bundle.version,
                outcome = outcome.as_ref(),
                refusal = result.refusal.map(<&str>::from),
                deferred,
                "runtime update completed"
            );
            if let Some(rollout) = &request.rollout {
                self.log_exclusion(&request, rollout, outcome).await;
            }
        }
        Ok(())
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

impl<Repo, Machines, Registry, Time, SetupNotifier> RuntimeUpdateAdmin
    for ComputerOperator<Repo, Machines, Registry, Time, SetupNotifier>
where
    Repo: ComputerRepo + ComputerAgents + OvercommitRepo + ComputerMoves + RuntimeUpdates,
    Machines: Fleets,
    Machines: GuestRuntimeUpdate,
    Registry: Harnesses,
    Time: Clock,
    SetupNotifier: SetupNotices,
{
    #[tracing::instrument(name = "computer.runtime_update.request", skip_all, fields(computer_id = %computer, recorded = tracing::field::Empty), err)]
    async fn request(
        &self,
        computer: ComputerId,
        bundle: &RuntimeBundle,
    ) -> Result<RuntimeUpdateRequested, ComputerError> {
        // The updater downloads only from the bucket its enrollment named,
        // which this deployment resolves the same way: refuse anything else
        // now rather than at the claim.
        let origin = self
            .deployment
            .deployment()
            .map_err(internal)?
            .runtime_bucket_url
            .and_then(|url| BundleOrigin::new(url).ok());
        if !origin.is_some_and(|origin| bundle.valid(&origin)) {
            return Ok(RuntimeUpdateRequested::NotFromBucket);
        }
        let hosts = self.driven_hosts().await?;
        let recorded = self
            .repo
            .request_runtime_update(computer, bundle, &hosts)
            .await
            .map_err(internal)?;
        tracing::Span::current().record("recorded", recorded.is_some());
        Ok(recorded.map_or(
            RuntimeUpdateRequested::Ineligible,
            RuntimeUpdateRequested::Recorded,
        ))
    }

    async fn outcome(&self, id: uuid::Uuid) -> Result<Option<RuntimeUpdateResult>, ComputerError> {
        self.repo.runtime_update_outcome(id).await.map_err(internal)
    }

    #[tracing::instrument(name = "computer.runtime_update.abandon", skip_all, fields(update_id = %id, abandoned = tracing::field::Empty), err)]
    async fn abandon(&self, id: uuid::Uuid) -> Result<RuntimeUpdateAbandoned, ComputerError> {
        let abandoned = self
            .repo
            .abandon_runtime_update(id)
            .await
            .map_err(internal)?;
        let kind = match abandoned {
            RuntimeUpdateAbandoned::Abandoned => "abandoned",
            RuntimeUpdateAbandoned::NotFound => "not_found",
            RuntimeUpdateAbandoned::Settled(_) => "settled",
            RuntimeUpdateAbandoned::Started => "started",
        };
        tracing::Span::current().record("abandoned", kind);
        Ok(abandoned)
    }

    #[tracing::instrument(name = "computer.runtime_update.clear_hold", skip_all, fields(update_id = %id, cleared = tracing::field::Empty), err)]
    async fn clear_hold(&self, id: uuid::Uuid) -> Result<RuntimeUpdateHoldCleared, ComputerError> {
        let cleared = self
            .repo
            .clear_runtime_update_hold(id)
            .await
            .map_err(internal)?;
        let kind = match cleared {
            RuntimeUpdateHoldCleared::Cleared => "cleared",
            RuntimeUpdateHoldCleared::NotFound => "not_found",
            RuntimeUpdateHoldCleared::NotHeld(_) => "not_held",
        };
        tracing::Span::current().record("cleared", kind);
        Ok(cleared)
    }
}
