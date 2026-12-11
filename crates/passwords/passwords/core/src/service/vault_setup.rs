//! Automatic setup of every team's vault: a backfill requests it for each team
//! that has none (new teams within a pass of their creation), the resume
//! worker sets it up, and a team's first authorized write sets up one the
//! backfill has not reached yet.
//!
//! Every path here runs under the team lease. The first write that finds no
//! namespace records a setup request and asks the provisioner synchronously; a
//! later write finds the request and returns `SettingUp` at once, leaving the
//! resume worker to finish it. A missing namespace that existed before is drift:
//! it is recorded for an operator and never recreated.
use super::*;
use std::time::Duration;

/// How long the first write waits for the provisioner while holding the lease.
const FIRST_ATTEMPT: Duration = Duration::from_secs(8);

/// Teams a backfill pass requests setup for at most: one small wave that the
/// resume worker drains cleanly before another wave is requested.
const BACKFILL_BATCH: i64 = 25;

/// Teams one replica attempts per resume pass (excluding teams busy on another
/// replica). Keeping the SQL batch wider lets replicas fan out across due
/// teams without colliding on advisory locks while bounding the write rate.
const MAX_RESUMES_PER_PASS: usize = 5;

/// Summary of one `resume_vault_setup` pass so the worker can back off
/// backfill while OpenBao is unavailable or the current wave is still draining.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VaultSetupPass {
    /// Teams this pass attempted (excluding teams busy on another replica).
    pub attempted: usize,
    /// True when at least one team reached the provider without `Unavailable`.
    pub provider_ok: bool,
    /// True when a team hit a provider-unavailable failure and the pass
    /// stopped early instead of hammering an unavailable vault.
    pub unavailable: bool,
    /// True when more due teams remained beyond the per-pass cap or were busy
    /// on another replica.
    pub backlog_remaining: bool,
}

impl VaultSetupPass {
    /// Enqueue more teams only when OpenBao is healthy and the current wave drained.
    pub fn ready_for_backfill(self) -> bool {
        !self.unavailable && !self.backlog_remaining
    }
}

enum ResumeOutcome {
    Resolved,
    Busy,
    Finished,
    Unavailable,
}

impl PasswordService {
    /// Decide what a missing namespace means for this team and, on its first
    /// write, set the vault up. `Ok` means the namespace now exists.
    #[tracing::instrument(skip_all, err, name = "passwords.vault.setup", fields(team_id = %team.0, trigger = "lazy", outcome = tracing::field::Empty, created = tracing::field::Empty))]
    pub(crate) async fn ensure_vault(&self, team: TeamId) -> Result<(), Error> {
        if !self.setup.configured() {
            tracing::Span::current().record("outcome", "not_configured");
            return Err(Error::NotProvisioned);
        }
        let result = match self.repository.vault_setup(team).await? {
            Some(VaultSetupState::Ready) => self.drift(team).await,
            Some(VaultSetupState::NeedsRecovery) => Err(Error::NeedsRecovery),
            Some(VaultSetupState::Failed) => Err(Error::SetupFailed),
            Some(VaultSetupState::SettingUp) => Err(Error::SettingUp),
            None if self.repository.has_vault_values(team).await? => self.drift(team).await,
            None if !self.repository.request_vault_setup(team).await? => Err(Error::SettingUp),
            None => return self.attempt_setup(team, FIRST_ATTEMPT).await,
        };
        tracing::Span::current().record("outcome", outcome(&result));
        result
    }

    /// The namespace existed once: record it for an operator, never recreate it.
    async fn drift(&self, team: TeamId) -> Result<(), Error> {
        self.repository
            .record_vault_setup(team, VaultSetupState::NeedsRecovery)
            .await?;
        tracing::warn!(team_id = %team.0, "passwords team vault is missing after it existed; needs recovery");
        Err(Error::NeedsRecovery)
    }

    /// Ask the provisioner once and record what it answered. A timeout or
    /// provisioner failure leaves the request for the resume worker.
    async fn attempt_setup(&self, team: TeamId, deadline: Duration) -> Result<(), Error> {
        let (state, result) = match self.setup.provision(team, deadline).await {
            Ok(provisioned) => {
                tracing::Span::current().record("created", provisioned.created);
                (VaultSetupState::Ready, Ok(()))
            }
            Err(SetupError::Incompatible) => (VaultSetupState::Failed, Err(Error::SetupFailed)),
            Err(SetupError::Unavailable) => (VaultSetupState::SettingUp, Err(Error::SettingUp)),
        };
        self.repository.record_vault_setup(team, state).await?;
        tracing::Span::current().record("outcome", outcome(&result));
        result
    }

    /// While this team's setup is unfinished, a provider failure means "still
    /// setting up" (a partly created vault), not a generic outage.
    pub(crate) async fn while_setting_up(&self, team: TeamId, error: Error) -> Error {
        if !self.setup.configured() {
            return error;
        }
        match self.repository.vault_setup(team).await {
            Ok(Some(VaultSetupState::SettingUp)) => Error::SettingUp,
            _ => error,
        }
    }

    /// Release the lease before a `SettingUp` failure returns, so the next
    /// writer and the resume worker can take it without waiting for the
    /// connection's queued rollback.
    pub(crate) async fn settle(lock: Box<dyn ItemLock>, error: Error) -> Error {
        if error == Error::SettingUp
            && let Err(release) = lock.release().await
        {
            tracing::warn!(error = %release, "passwords lease release after vault setup failed");
        }
        error
    }

    /// Finish setups a write started: each due team under its lease, rechecking
    /// that the request is still open. Closed and deleted teams are never due.
    ///
    /// Caps non-busy attempts per pass so one replica never floods OpenBao, and
    /// stops the current pass on provider unavailability instead of hammering a
    /// down vault across every remaining due team.
    #[tracing::instrument(skip_all, err, name = "passwords.vault.setup.resume", fields(due = tracing::field::Empty, attempted = tracing::field::Empty, unavailable = tracing::field::Empty))]
    pub async fn resume_vault_setup(&self) -> Result<VaultSetupPass, Error> {
        if !self.setup.configured() {
            return Ok(VaultSetupPass::default());
        }
        let due = self.repository.vault_setup_due().await?;
        tracing::Span::current().record("due", due.len());
        let mut pass = VaultSetupPass::default();
        for setup in due {
            if pass.attempted >= MAX_RESUMES_PER_PASS {
                pass.backlog_remaining = true;
                break;
            }
            match self
                .resume_one(setup.team, setup.requested_trace_id.as_deref())
                .await
            {
                Ok(ResumeOutcome::Resolved) => {}
                Ok(ResumeOutcome::Busy) => {
                    pass.backlog_remaining = true;
                }
                Ok(ResumeOutcome::Finished) => {
                    pass.attempted += 1;
                    pass.provider_ok = true;
                }
                Ok(ResumeOutcome::Unavailable) => {
                    pass.attempted += 1;
                    pass.unavailable = true;
                    break;
                }
                Err(error) => {
                    pass.attempted += 1;
                    tracing::warn!(team_id = %setup.team.0, error = %error, "passwords vault setup resume failed; retained for retry");
                }
            }
        }
        tracing::Span::current().record("attempted", pass.attempted);
        tracing::Span::current().record("unavailable", pass.unavailable);
        Ok(pass)
    }

    /// `requested_trace_id` names the write that requested this setup, so the
    /// resumed attempt can be found from it.
    #[tracing::instrument(skip_all, err, name = "passwords.vault.setup", fields(team_id = %team.0, trigger = "resume", requested_trace_id = requested_trace_id, outcome = tracing::field::Empty, created = tracing::field::Empty))]
    async fn resume_one(
        &self,
        team: TeamId,
        requested_trace_id: Option<&str>,
    ) -> Result<ResumeOutcome, Error> {
        let lock = match self.repository.lock(team, ItemId(Uuid::nil())).await {
            Ok(lock) => lock,
            Err(Error::Busy) => {
                tracing::Span::current().record("outcome", "busy");
                return Ok(ResumeOutcome::Busy);
            }
            Err(error) => return Err(error),
        };
        if self.repository.vault_setup(team).await? != Some(VaultSetupState::SettingUp) {
            tracing::Span::current().record("outcome", "resolved");
            lock.release().await?;
            return Ok(ResumeOutcome::Resolved);
        }
        let result = match self.attempt_setup(team, FIRST_ATTEMPT).await {
            Ok(()) | Err(Error::SetupFailed) => Ok(ResumeOutcome::Finished),
            Err(Error::SettingUp) => Ok(ResumeOutcome::Unavailable),
            Err(error) => Err(error),
        };
        lock.release().await?;
        result
    }

    /// Request setup for teams that have never asked for one: each new team
    /// within a pass of its creation, and every older team once, so a team's
    /// vault exists before its first save. The resume worker then sets them
    /// up; a first save still sets up a team this has not reached.
    #[tracing::instrument(skip_all, err, name = "passwords.vault.setup.backfill", fields(requested = tracing::field::Empty))]
    pub async fn request_missing_vault_setups(&self) -> Result<(), Error> {
        if !self.setup.configured() {
            return Ok(());
        }
        let requested = self
            .repository
            .request_missing_vault_setups(BACKFILL_BATCH)
            .await?;
        tracing::Span::current().record("requested", requested);
        Ok(())
    }

    /// Readiness of the team's vault for a current human member. Read-only: it
    /// never starts a setup.
    #[tracing::instrument(skip_all, err, name = "passwords.vault.readiness", fields(team_id = %team.0))]
    pub async fn vault_readiness(
        &self,
        actor: &Actor,
        team: TeamId,
    ) -> Result<VaultReadiness, Error> {
        self.membership(actor, team).await?;
        Ok(self.repository.vault_setup(team).await?.into())
    }
}

fn outcome(result: &Result<(), Error>) -> &'static str {
    match result {
        Ok(()) => "ready",
        Err(Error::SettingUp) => "setting_up",
        Err(Error::SetupFailed) => "incompatible",
        Err(Error::NeedsRecovery) => "needs_recovery",
        Err(_) => "failed",
    }
}

#[cfg(test)]
mod test;
