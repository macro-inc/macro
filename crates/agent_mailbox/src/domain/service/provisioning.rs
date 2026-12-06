//! Every seated agent teammate has its mailbox from its creation, and a
//! removed one has none.
//!
//! The invite makes the mailbox at once ([`AgentMailboxService::provision`]).
//! The reconciler ([`AgentMailboxService::reconcile`], run by email_service
//! every 30 seconds) makes it for any seated agent still without one (a
//! failed attempt, the provider's mailbox cap, an agent from before mailboxes
//! were made at creation), putting each failed agent off from 30 seconds to
//! an hour, and releases the mailbox of any agent no longer seated, whose
//! removal could not.

use macro_user_id::user_id::MacroUserIdStr;
use opentelemetry::KeyValue;
use tracing::Instrument;

use super::{AgentMailboxService, MailboxAddress, internal};
use crate::domain::models::{AgentMailboxError, MailboxSetup, ProvisionFailure, Reconciled};
use crate::domain::ports::{
    AgentDirectory, AgentMailboxRepository, MailChanges, MailProvider, TeammatesRollout,
};

/// Most agents one reconcile round makes mailboxes for, and most it
/// releases.
pub const RECONCILE_BATCH: u8 = 10;
/// How long a claimed agent is held from other replicas: longer than its
/// provider calls at their slowest.
pub const PROVISION_LEASE: chrono::Duration = chrono::Duration::minutes(5);

/// The meter the counts are on.
const METER_NAME: &str = "agent_mailbox";
/// Counter of attempts to make a mailbox, by `outcome` (`provisioned` or a
/// [`ProvisionFailure`]).
pub const PROVISIONS: &str = "agent_mailbox.provisions";
/// Counter of releases of an unseated agent's mailbox, by `outcome`.
pub const RECONCILE_RELEASES: &str = "agent_mailbox.reconcile_releases";

/// How one attempt to make a mailbox ended, as its span and count say.
#[derive(Clone, Copy)]
enum ProvisionOutcome {
    Provisioned,
    Failed(ProvisionFailure),
}

impl ProvisionOutcome {
    fn name(self) -> &'static str {
        match self {
            Self::Provisioned => "provisioned",
            Self::Failed(failure) => failure.into(),
        }
    }
}

/// How one reconcile release ended, as its count says.
#[derive(Clone, Copy, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
enum ReleaseOutcome {
    Released,
    Failed,
}

/// The stored reason a failed attempt gives.
fn failure_of(error: &AgentMailboxError) -> ProvisionFailure {
    match error {
        AgentMailboxError::MailboxLimit => ProvisionFailure::MailboxLimit,
        AgentMailboxError::Unavailable | AgentMailboxError::SendInProgress => {
            ProvisionFailure::ProviderUnavailable
        }
        AgentMailboxError::Rejected
        | AgentMailboxError::Invalid(_)
        | AgentMailboxError::NotFound
        | AgentMailboxError::NotInChannel
        | AgentMailboxError::QueueFull
        | AgentMailboxError::TooManyExpectations => ProvisionFailure::Rejected,
        AgentMailboxError::KeyRefused => ProvisionFailure::KeyRefused,
        AgentMailboxError::NotAnAgent => ProvisionFailure::TeammatesOff,
        AgentMailboxError::Internal(_) => ProvisionFailure::Internal,
    }
}

fn count(name: &'static str, outcome: &str) {
    opentelemetry::global::meter(METER_NAME)
        .u64_counter(name)
        .build()
        .add(1, &[KeyValue::new("outcome", outcome.to_owned())]);
}

impl<Repository, Provider, Directory, Rollout, Changes>
    AgentMailboxService<Repository, Provider, Directory, Rollout, Changes>
where
    Repository: AgentMailboxRepository,
    Provider: MailProvider,
    Directory: AgentDirectory,
    Rollout: TeammatesRollout,
    Changes: MailChanges,
{
    /// Make the agent's mailbox now, as its invite does. A failure is
    /// recorded for the reconciler's retry and shown to its team admins;
    /// the caller only logs it.
    #[tracing::instrument(
        name = "agent_mailbox.provision",
        skip_all,
        fields(outcome = tracing::field::Empty),
        err
    )]
    pub async fn provision(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<MailboxAddress, AgentMailboxError> {
        let made = self.ensure(agent).await;
        self.settle(agent, made.as_ref().map(|_| ()).map_err(failure_of))
            .await?;
        let (_, provisioned) = made?;
        Ok(MailboxAddress {
            address: provisioned.address,
            vendor_mode: self.vendor_mode,
        })
    }

    /// Record how an attempt to make the agent's mailbox ended: forget its
    /// failures, or put its next attempt off.
    async fn settle(
        &self,
        agent: &MacroUserIdStr<'_>,
        made: Result<(), ProvisionFailure>,
    ) -> Result<(), AgentMailboxError> {
        let outcome = match made {
            Ok(()) => {
                self.repository
                    .clear_provisioning(agent)
                    .await
                    .map_err(internal)?;
                ProvisionOutcome::Provisioned
            }
            Err(failure) => {
                tracing::warn!(
                    agent_mailbox.provision_failure = failure.as_ref(),
                    "could not make an agent teammate's mailbox; retrying later"
                );
                self.repository
                    .record_provision_failure(agent, failure)
                    .await
                    .map_err(internal)?;
                ProvisionOutcome::Failed(failure)
            }
        };
        tracing::Span::current().record("outcome", outcome.name());
        count(PROVISIONS, outcome.name());
        Ok(())
    }

    /// Where the agent's mailbox stands, for its team admins. `NotAnAgent`
    /// for anyone but a seated agent teammate.
    #[tracing::instrument(
        name = "agent_mailbox.setup",
        skip_all,
        fields(agent_mailbox.setup = tracing::field::Empty),
        err
    )]
    pub async fn setup(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<MailboxSetup, AgentMailboxError> {
        self.directory
            .agent_name(agent)
            .await
            .map_err(internal)?
            .ok_or(AgentMailboxError::NotAnAgent)?;
        let mailbox = self.repository.mailbox(agent).await.map_err(internal)?;
        let ready = mailbox
            .filter(|mailbox| mailbox.ready)
            .and_then(|mailbox| mailbox.provider);
        let setup = match ready {
            Some(provisioned) => MailboxSetup::Ready {
                address: provisioned.address,
            },
            None => match self
                .repository
                .provision_attempt(agent)
                .await
                .map_err(internal)?
            {
                Some(attempt) => MailboxSetup::Failed {
                    reason: attempt.failure,
                    attempts: attempt.attempts,
                    retry_at: attempt.retry_at,
                },
                None => MailboxSetup::Pending,
            },
        };
        let state: &'static str = (&setup).into();
        tracing::Span::current().record("agent_mailbox.setup", state);
        Ok(setup)
    }

    /// One reconcile round: make the mailboxes due, then release those of
    /// agents no longer seated. A round with work is one
    /// `agent_mailbox.reconcile` span with a child per agent; a round with
    /// nothing to do records none. An error is only a failed claim or read.
    pub async fn reconcile(&self) -> Result<Reconciled, AgentMailboxError> {
        let due = self
            .repository
            .claim_provisioning(RECONCILE_BATCH, PROVISION_LEASE)
            .await
            .map_err(internal)?;
        let unseated = self
            .repository
            .unseated(RECONCILE_BATCH)
            .await
            .map_err(internal)?;
        if due.is_empty() && unseated.is_empty() {
            return Ok(Reconciled::default());
        }
        let span = tracing::info_span!(
            "agent_mailbox.reconcile",
            agent_mailbox.due = due.len(),
            agent_mailbox.unseated = unseated.len(),
        );
        Ok(self.reconcile_round(&due, &unseated).instrument(span).await)
    }

    async fn reconcile_round(
        &self,
        due: &[MacroUserIdStr<'static>],
        unseated: &[MacroUserIdStr<'static>],
    ) -> Reconciled {
        let mut round = Reconciled::default();
        for agent in due {
            let span = tracing::info_span!(
                "agent_mailbox.provision",
                trigger = "reconcile",
                outcome = tracing::field::Empty,
            );
            let made = async {
                let made = self.ensure(agent).await.map(|_| ()).map_err(|error| {
                    if let AgentMailboxError::Internal(report) = &error {
                        tracing::error!(error = ?report, "could not make an agent teammate's mailbox");
                    }
                    failure_of(&error)
                });
                let settled = self.settle(agent, made).await;
                if let Err(error) = &settled {
                    tracing::error!(error = %error, "could not record a mailbox attempt");
                }
                made.is_ok()
            }
            .instrument(span)
            .await;
            if made {
                round.provisioned += 1;
            } else {
                round.failed += 1;
            }
        }

        for agent in unseated {
            let released = self
                .release(agent)
                .instrument(tracing::info_span!("agent_mailbox.reconcile_release"))
                .await;
            let outcome = if released.is_ok() {
                round.released += 1;
                ReleaseOutcome::Released
            } else {
                round.release_failed += 1;
                ReleaseOutcome::Failed
            };
            count(RECONCILE_RELEASES, outcome.into());
        }
        round
    }
}
