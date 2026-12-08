//! Outbound adapter for [`SignupRecoveryPort`] backed by MacroDB, FusionAuth,
//! teams invites, and the fail-closed user deletion gateway.

use std::{future::Future, time::Duration};

use email_types::email::service::pubsub::LinkManagerSender;
use fusionauth::{FusionAuthClient, error::FusionAuthClientError};
use macro_db_client::user::signup_recovery::{
    ExistingSignupAccount, OrphanCleanupLock, find_existing_signup_account,
    rekey_unconfirmed_signup,
};
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use sqs_client::email::LinkManagerMessage;
use teams_core::team_repo::TeamService;
use tracing::Instrument;
use uuid::Uuid;

use crate::service::user::{
    delete_user::{UserDeletionGateway, delete_user_data},
    signup_recovery::{FusionAuthUserPresence, IncomingSignup, SignupRecoveryPort},
};

/// Upper bound on verifying whether an existing `macro_user.id` still exists in
/// FusionAuth, so a stalled FusionAuth admin call fails closed quickly.
const FUSIONAUTH_USER_CHECK_TIMEOUT: Duration = Duration::from_secs(5);

/// Upper bound on synchronous fail-closed orphan cleanup during `user.create`,
/// staying below FusionAuth's 15 s webhook read timeout so retries do not pile up.
const ORPHAN_CLEANUP_TIMEOUT: Duration = Duration::from_secs(10);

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
        Ok(find_existing_signup_account(self.db, email).await?)
    }

    async fn resolve_is_agent(&self, email: &str, requested_agent: bool) -> anyhow::Result<bool> {
        Ok(requested_agent || self.agent_invites.has_pending_agent_invite(email).await?)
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
    ) -> anyhow::Result<FusionAuthUserPresence> {
        let user_id = fusionauth_user_id.to_string();
        let outcome = tokio::time::timeout(
            FUSIONAUTH_USER_CHECK_TIMEOUT,
            self.auth_client.get_user_active(&user_id),
        )
        .await
        .map_err(|_| anyhow::anyhow!("timed out verifying existing FusionAuth user"))?;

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
            Err(error) => Err(error.into()),
        }
    }

    async fn rekey_unconfirmed_signup(
        &self,
        old_id: &Uuid,
        incoming: &IncomingSignup<'_>,
        existing_user_id: &str,
        is_agent: bool,
    ) -> anyhow::Result<bool> {
        Ok(rekey_unconfirmed_signup(
            self.db,
            old_id,
            incoming.fusionauth_user_id,
            incoming.username,
            incoming.email,
            existing_user_id,
            incoming.is_verified,
            is_agent,
        )
        .await?)
    }

    #[tracing::instrument(
        name = "auth.signup_recovery.cleanup_orphan",
        skip_all,
        fields(existing_macro_user_id = %account_id, profile_count = tracing::field::Empty),
        err
    )]
    async fn cleanup_orphaned_account(&self, account_id: &Uuid) -> anyhow::Result<()> {
        let Some(lock) = OrphanCleanupLock::try_acquire(self.db, *account_id).await? else {
            anyhow::bail!("orphaned account cleanup already in progress");
        };

        let cleanup_result = tokio::time::timeout(ORPHAN_CLEANUP_TIMEOUT, async {
            let user_ids = macro_db_client::user::get::get_user_profiles_by_fusionauth_user_id(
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
        .await;

        lock.release().await;

        cleanup_result.map_err(|_| anyhow::anyhow!("timed out cleaning up orphaned account"))??;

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
