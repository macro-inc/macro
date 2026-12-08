//! Outbound adapter for [`SignupRecoveryPort`] backed by MacroDB, FusionAuth,
//! teams invites, and the fail-closed user deletion gateway.

use std::{future::Future, time::Duration};

use email_types::email::service::pubsub::LinkManagerSender;
use fusionauth::{
    FusionAuthClient,
    error::{FusionAuthClientError, SERVICE_NAME as FUSIONAUTH_SERVICE_NAME},
};
use macro_db_client::user::signup_recovery::{
    ExistingSignupAccount, OrphanCleanupLock, find_existing_signup_account,
    rekey_unconfirmed_signup,
};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqs_client::email::LinkManagerMessage;
use teams_core::team_repo::TeamService;
use tokio::{
    sync::{Semaphore, SemaphorePermit},
    time::Instant,
};
use tracing::Instrument;
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;

use crate::service::user::{
    delete_user::{UserDeletionGateway, delete_user_data},
    signup_recovery::{
        FusionAuthUserPresence, IncomingSignup, SignupRecoveryError, SignupRecoveryPort,
    },
};

/// Single request-wide budget for the full signup recovery path (FusionAuth
/// verification + lock acquisition + orphan cleanup + lock release), reserving
/// at least 6 s of FusionAuth's 15 s read timeout for fresh onboarding.
const SIGNUP_RECOVERY_DEADLINE: Duration = Duration::from_secs(9);

/// Per-call ceiling for verifying whether an existing `macro_user.id` still
/// exists in FusionAuth (also bounded by the remaining request-wide budget).
const FUSIONAUTH_USER_CHECK_MAX_TIMEOUT: Duration = Duration::from_secs(3);

/// Cap on concurrent account-deletion advisory-lock connections per replica
/// (out of a 25-connection production pool) so retained lock sessions cannot
/// exhaust the shared `PgPool` needed by deletion queries and normal traffic.
const MAX_CONCURRENT_ACCOUNT_DELETION_LOCKS: usize = 4;

static ACCOUNT_DELETION_LOCK_PERMITS: Semaphore =
    Semaphore::const_new(MAX_CONCURRENT_ACCOUNT_DELETION_LOCKS);

/// Why acquiring the per-account deletion guard did not proceed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum AccountDeletionLockError {
    /// Another `user.delete.complete` webhook or signup recovery already holds
    /// the advisory lock for this account.
    #[error("account deletion already in progress")]
    AlreadyInProgress,
    /// The static replica semaphore was unexpectedly closed.
    #[error("account deletion concurrency semaphore closed")]
    SemaphoreClosed,
    /// Database error while acquiring the advisory lock.
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Shared exclusion guard acquired by `user.delete.complete`, orphan cleanup,
/// and unconfirmed-signup re-keying before mutating or reading profile IDs for
/// an account.
///
/// Awaits a bounded replica concurrency permit (holding no DB connection while
/// queued, so non-retried `user.delete.complete` webhooks wait for a slot
/// instead of being discarded with 503) before taking the non-blocking Postgres
/// session advisory lock.
pub(crate) struct AccountDeletionGuard {
    lock: OrphanCleanupLock,
    _permit: SemaphorePermit<'static>,
}

impl AccountDeletionGuard {
    /// Waits for a replica concurrency permit (holding no DB connection while
    /// waiting), then tries to acquire the Postgres advisory lock for
    /// `account_id` without blocking.
    pub(crate) async fn acquire(
        db: &PgPool,
        account_id: Uuid,
    ) -> Result<Self, AccountDeletionLockError> {
        let permit = ACCOUNT_DELETION_LOCK_PERMITS
            .acquire()
            .await
            .map_err(|_| AccountDeletionLockError::SemaphoreClosed)?;

        let Some(lock) = OrphanCleanupLock::try_acquire(db, account_id).await? else {
            return Err(AccountDeletionLockError::AlreadyInProgress);
        };

        Ok(Self {
            lock,
            _permit: permit,
        })
    }

    /// Explicitly unlocks the Postgres advisory lock and releases the permit.
    pub(crate) async fn release(self) {
        self.lock.release().await;
    }
}

/// Looks up whether a signup email has a pending team invite requesting an
/// agent account. Narrow trait so integration tests can supply a stub without
/// implementing all of `TeamService`.
pub(crate) trait AgentInviteLookup: Send + Sync {
    fn has_pending_agent_invite(
        &self,
        email: &str,
    ) -> impl Future<Output = anyhow::Result<bool>> + Send;
}

impl<T> AgentInviteLookup for T
where
    T: TeamService<stripe_sdk_types::StripeSdk> + Sync,
{
    async fn has_pending_agent_invite(&self, email: &str) -> anyhow::Result<bool> {
        let user_id = MacroUserIdStr::try_from_email(email)?;
        let invites = self.get_user_invites(&user_id).await?;

        Ok(invites.iter().any(|invite| invite.is_agent))
    }
}

/// Live Postgres + FusionAuth + deletion adapter for `create_user_webhook`.
pub(crate) struct SignupRecoveryAdapter<'a, A, G> {
    pub db: &'a PgPool,
    pub auth_client: &'a FusionAuthClient,
    pub agent_invites: &'a A,
    pub user_deletion: &'a G,
    pub sqs_client: Option<&'a sqs_client::SQS>,
    recovery_deadline: Instant,
}

impl<'a, A, G> SignupRecoveryAdapter<'a, A, G> {
    /// Creates an adapter bounded by one request-wide recovery deadline.
    pub(crate) fn new(
        db: &'a PgPool,
        auth_client: &'a FusionAuthClient,
        agent_invites: &'a A,
        user_deletion: &'a G,
        sqs_client: Option<&'a sqs_client::SQS>,
    ) -> Self {
        Self {
            db,
            auth_client,
            agent_invites,
            user_deletion,
            sqs_client,
            recovery_deadline: Instant::now() + SIGNUP_RECOVERY_DEADLINE,
        }
    }

    fn remaining_budget(&self) -> Option<Duration> {
        self.recovery_deadline
            .checked_duration_since(Instant::now())
    }
}

impl<A, G> SignupRecoveryPort for SignupRecoveryAdapter<'_, A, G>
where
    A: AgentInviteLookup,
    G: UserDeletionGateway,
{
    async fn find_existing_account(
        &self,
        email: &str,
    ) -> anyhow::Result<Option<ExistingSignupAccount>> {
        let Some(budget) = self.remaining_budget() else {
            anyhow::bail!("signup recovery deadline exceeded before account lookup");
        };
        tokio::time::timeout(budget, find_existing_signup_account(self.db, email))
            .await
            .map_err(|_| anyhow::anyhow!("timed out looking up existing signup account"))?
            .map_err(Into::into)
    }

    async fn resolve_is_agent(&self, email: &str, requested_agent: bool) -> anyhow::Result<bool> {
        if requested_agent {
            return Ok(true);
        }
        let Some(budget) = self.remaining_budget() else {
            anyhow::bail!("signup recovery deadline exceeded before agent invite lookup");
        };
        tokio::time::timeout(budget, self.agent_invites.has_pending_agent_invite(email))
            .await
            .map_err(|_| anyhow::anyhow!("timed out checking pending agent invites"))?
    }

    #[tracing::instrument(
        name = "auth.signup_recovery.check_fusionauth",
        skip_all,
        fields(
            existing_macro_user_id = %fusionauth_user_id,
            presence = tracing::field::Empty,
        ),
        err
    )]
    async fn check_fusionauth_user(
        &self,
        fusionauth_user_id: &Uuid,
    ) -> Result<FusionAuthUserPresence, SignupRecoveryError> {
        let fusionauth_timeout = UpstreamError {
            service: FUSIONAUTH_SERVICE_NAME,
            failure: UpstreamFailure::Unavailable,
        };
        let Some(budget) = self.remaining_budget() else {
            return Err(SignupRecoveryError::FusionAuthUnavailable(
                fusionauth_timeout,
            ));
        };
        let timeout = budget.min(FUSIONAUTH_USER_CHECK_MAX_TIMEOUT);

        let user_id = fusionauth_user_id.to_string();
        let outcome = tokio::time::timeout(timeout, self.auth_client.get_user_active(&user_id))
            .await
            .map_err(|_| SignupRecoveryError::FusionAuthUnavailable(fusionauth_timeout))?;

        let span = tracing::Span::current();
        match outcome {
            Ok(active) => {
                span.record(
                    "presence",
                    if active {
                        "present_active"
                    } else {
                        "present_inactive"
                    },
                );
                Ok(FusionAuthUserPresence::Present { active })
            }
            Err(FusionAuthClientError::UserDoesNotExist) => {
                span.record("presence", "absent");
                Ok(FusionAuthUserPresence::Absent)
            }
            Err(error) => match error.upstream() {
                Some(upstream) => Err(SignupRecoveryError::FusionAuthUnavailable(upstream)),
                None => Err(SignupRecoveryError::Infrastructure(error.into())),
            },
        }
    }

    async fn rekey_unconfirmed_signup(
        &self,
        old_id: &Uuid,
        incoming: &IncomingSignup<'_>,
        existing_user_id: &str,
        is_agent: bool,
    ) -> anyhow::Result<bool> {
        let Some(lock_budget) = self.remaining_budget() else {
            anyhow::bail!("signup recovery deadline exceeded before re-keying");
        };

        // Serialize with `user.delete.complete` on the same account id so a
        // deletion in flight cannot run `leave_teams` against an adopted profile.
        let guard =
            tokio::time::timeout(lock_budget, AccountDeletionGuard::acquire(self.db, *old_id))
                .await
                .map_err(|_| anyhow::anyhow!("timed out acquiring account guard for re-key"))??;

        let rekey_result: anyhow::Result<bool> = match self.remaining_budget() {
            Some(rekey_budget) => {
                match tokio::time::timeout(
                    rekey_budget,
                    rekey_unconfirmed_signup(
                        self.db,
                        old_id,
                        incoming.fusionauth_user_id,
                        incoming.username,
                        incoming.email,
                        existing_user_id,
                        incoming.is_verified,
                        is_agent,
                    ),
                )
                .await
                {
                    Ok(inner) => inner.map_err(Into::into),
                    Err(_) => Err(anyhow::anyhow!("timed out re-keying unconfirmed signup")),
                }
            }
            None => Err(anyhow::anyhow!("timed out re-keying unconfirmed signup")),
        };

        if let Some(release_budget) = self.remaining_budget() {
            let _ = tokio::time::timeout(release_budget, guard.release()).await;
        } else {
            drop(guard);
        }

        rekey_result
    }

    #[tracing::instrument(
        name = "auth.signup_recovery.cleanup_orphan",
        skip_all,
        fields(existing_macro_user_id = %account_id, profile_count = tracing::field::Empty),
        err
    )]
    async fn cleanup_orphaned_account(&self, account_id: &Uuid) -> anyhow::Result<()> {
        let Some(lock_budget) = self.remaining_budget() else {
            anyhow::bail!("signup recovery deadline exceeded before orphan cleanup");
        };

        let guard = tokio::time::timeout(
            lock_budget,
            AccountDeletionGuard::acquire(self.db, *account_id),
        )
        .await
        .map_err(|_| anyhow::anyhow!("timed out acquiring orphan cleanup lock"))??;

        let cleanup_result: anyhow::Result<()> = match self.remaining_budget() {
            Some(cleanup_budget) => {
                match tokio::time::timeout(cleanup_budget, async {
                    // Re-read profiles strictly inside the exclusion guard so an
                    // in-flight `user.delete.complete` cannot race on shared
                    // `macro|<email>` profile IDs.
                    let user_ids =
                        macro_db_client::user::get::get_user_profiles_by_fusionauth_user_id(
                            self.db,
                            &account_id.to_string(),
                        )
                        .await?;
                    tracing::Span::current().record("profile_count", user_ids.len());

                    let users = user_ids
                        .into_iter()
                        .map(MacroUserIdStr::try_from)
                        .collect::<Result<Vec<_>, _>>()?;

                    delete_user_data(self.user_deletion, account_id, &users)
                        .await
                        .map_err(|error| anyhow::anyhow!("{error:?}"))?;

                    Ok::<(), anyhow::Error>(())
                })
                .await
                {
                    Ok(inner) => inner,
                    Err(_) => Err(anyhow::anyhow!("timed out cleaning up orphaned account")),
                }
            }
            None => Err(anyhow::anyhow!("timed out cleaning up orphaned account")),
        };

        // Bound unlock to the remaining recovery budget (or drop the guard to
        // detach and close the session immediately if the deadline is spent).
        if let Some(release_budget) = self.remaining_budget() {
            let _ = tokio::time::timeout(release_budget, guard.release()).await;
        } else {
            drop(guard);
        }

        cleanup_result?;

        // Keyed by the old FusionAuth uuid, so enqueueing after durable cleanup
        // cannot race with the replacement account.
        if let Some(sqs_client) = self.sqs_client {
            let sqs_client = sqs_client.clone();
            let old_id = account_id.to_string();
            tokio::spawn(
                async move {
                    let message = LinkManagerMessage::DeleteUser {
                        fusionauth_user_id: old_id,
                    };
                    let _ = sqs_client
                        .enqueue_link_manager_notification(message, LinkManagerSender::Event)
                        .await
                        .inspect_err(|e| {
                            tracing::error!(error = ?e, "unable to enqueue orphaned email link deletion");
                        });
                }
                .in_current_span(),
            );
        }

        Ok(())
    }
}
