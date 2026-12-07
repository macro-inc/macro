//! Account deletion through the owning services, followed by MacroDB cleanup.

use std::{sync::Arc, time::Duration};

use contacts_core::ports::ContactListIngress;
use document_storage_service_client::DocumentStorageServiceClient;
use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use onboarding_core::ports::OnboardingRepo;
use rootcause::{
    Report,
    prelude::{IntoRootcause, ResultExt},
};
use sqlx::PgPool;
use teams_core::team_repo::TeamService;
use uuid::Uuid;

use crate::service::user::delete_user::UserDeletionGateway;

/// HTTP, in-process team service, onboarding repository, contacts queue,
/// Stripe, and database adapter composed at authentication-service startup.
pub struct UserDeletionAdapter<
    T: TeamService<stripe_sdk_types::StripeSdk>,
    O: OnboardingRepo,
    C: ContactListIngress,
> {
    db: PgPool,
    documents: Arc<DocumentStorageServiceClient>,
    teams: Arc<T>,
    onboarding: O,
    contacts: Arc<C>,
    stripe: Arc<stripe::Client>,
    client: reqwest::Client,
    internal_key: String,
    harness_url: String,
    scheduled_action_url: String,
    agent_mailboxes: crate::outbound::agent_mailboxes::EmailServiceAgentMailboxes,
    connections: crate::outbound::agent_connections::CognitionDeletedAccountConnections,
}

impl<T: TeamService<stripe_sdk_types::StripeSdk>, O: OnboardingRepo, C: ContactListIngress>
    UserDeletionAdapter<T, O, C>
{
    /// Construct a bounded HTTP client. Redirects must not turn a failed
    /// internal DELETE into an unrelated successful response.
    ///
    /// `internal_key` is the fleet-wide internal service key that the agent
    /// harness and scheduled-action services validate. This service's own
    /// inbound key is a different secret and is rejected by them.
    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per owning service; the composition root wires them once"
    )]
    pub fn new(
        db: PgPool,
        documents: Arc<DocumentStorageServiceClient>,
        teams: Arc<T>,
        onboarding: O,
        contacts: Arc<C>,
        stripe: Arc<stripe::Client>,
        internal_key: String,
        harness_url: String,
        scheduled_action_url: String,
        agent_mailboxes: crate::outbound::agent_mailboxes::EmailServiceAgentMailboxes,
        connections: crate::outbound::agent_connections::CognitionDeletedAccountConnections,
    ) -> Result<Self, Report> {
        Ok(Self {
            db,
            documents,
            teams,
            onboarding,
            contacts,
            stripe,
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(300))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            internal_key,
            harness_url,
            scheduled_action_url,
            agent_mailboxes,
            connections,
        })
    }

    #[tracing::instrument(skip(self, base, user), fields(user = %user), err)]
    async fn delete_owned(
        &self,
        base: &str,
        resource: &str,
        user: &MacroUserIdStr<'static>,
    ) -> Result<(), Report> {
        let url = format!(
            "{}/{resource}/user/{}",
            base.trim_end_matches('/'),
            urlencoding::encode(user.as_ref())
        );
        let response = self
            .client
            .delete(url)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_key)
            .send()
            .await
            .context_with(|| format!("failed to delete user's {resource}"))?;
        let status = response.status();
        if status != reqwest::StatusCode::NO_CONTENT {
            tracing::error!(%status, "owning service rejected user cleanup request");
            return Err(rootcause::report!("user cleanup did not complete")
                .attach(format!("{resource}: {status}")));
        }
        Ok(())
    }
}

impl<T: TeamService<stripe_sdk_types::StripeSdk>, O: OnboardingRepo, C: ContactListIngress>
    UserDeletionGateway for UserDeletionAdapter<T, O, C>
{
    async fn delete_scheduled_actions(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.delete_owned(&self.scheduled_action_url, "scheduled-actions", user)
            .await
    }

    async fn delete_agent_sessions(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.delete_owned(&self.harness_url, "agent-sessions", user)
            .await
    }

    async fn delete_connections(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.connections
            .revoke_all(user)
            .await
            .context("failed to remove the user's connections")?;
        Ok(())
    }

    async fn delete_agent_mailbox(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.agent_mailboxes
            .release(user)
            .await
            .context("failed to delete the agent mailbox")?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), fields(user = %user), err)]
    async fn leave_teams(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.teams
            .remove_user_from_all_teams(user)
            .await
            .map_err(|error| Report::new(error).into_dynamic())
            .context("failed to remove user from teams")?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), fields(user = %user), err)]
    async fn delete_items(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.documents
            .delete_all_user_items(user.as_ref())
            .await
            .into_rootcause()
            .context("failed to delete user items")?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), fields(user = %user), err)]
    async fn delete_onboarding(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.onboarding
            .delete_row(user)
            .await
            .map_err(|error| Report::new(error).into_dynamic())
            .context("failed to delete user onboarding")?;
        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete_contacts(&self, user: &MacroUserIdStr<'static>) -> Result<(), Report> {
        self.contacts
            .user_deleted(user.clone())
            .await
            .context("failed to queue contacts deletion")?;
        Ok(())
    }

    #[tracing::instrument(skip(self, user), fields(user = %user), err)]
    async fn delete_profile(
        &self,
        user: &MacroUserIdStr<'static>,
        account: &Uuid,
    ) -> Result<(), Report> {
        let deleted =
            macro_db_client::user::delete_user::delete_user(&self.db, user.as_ref(), account)
                .await
                .context("failed to delete user profile")?;
        tracing::info!(organization_id = ?deleted.organization_id, "deleted user profile row");
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_billing_customer(&self, account: &Uuid) -> Result<(), Report> {
        let customer_id =
            match macro_db_client::macro_user::get_macro_user(&self.db, &account.to_string()).await
            {
                Ok(account) => account.stripe_customer_id,
                // A retry after the account row is gone has nothing left to delete.
                Err(error)
                    if matches!(
                        error.downcast_ref::<sqlx::Error>(),
                        Some(sqlx::Error::RowNotFound)
                    ) =>
                {
                    tracing::info!("account row already gone; no billing customer to delete");
                    None
                }
                Err(error) => Err(error.into_rootcause())
                    .context("failed to load account for billing cleanup")?,
            };
        let Some(customer_id) = customer_id else {
            tracing::info!("account has no billing customer; skipping customer deletion");
            return Ok(());
        };
        let customer_id: stripe::CustomerId = match customer_id.parse() {
            Ok(customer_id) => customer_id,
            // Local stacks store placeholder ids: there is nothing in Stripe to
            // delete, and failing here would block the deletion forever.
            Err(error) => {
                tracing::warn!(
                    error = ?error,
                    "stripe customer id is not a stripe id; skipping customer deletion"
                );
                return Ok(());
            }
        };

        stripe::Customer::delete(&self.stripe, &customer_id)
            .await
            .map(|_| {
                tracing::info!(stripe_customer_id = %customer_id, "deleted stripe customer");
            })
            .or_else(|error| match error {
                // Already deleted, for example by an earlier attempt.
                stripe::StripeError::Stripe(request)
                    if matches!(request.code, Some(stripe::ErrorCode::ResourceMissing)) =>
                {
                    tracing::info!(stripe_customer_id = %customer_id, "stripe customer already deleted");
                    Ok(())
                }
                error => Err(Report::new(error).into_dynamic()),
            })
            .context("failed to delete stripe customer")?;
        Ok(())
    }

    #[tracing::instrument(skip(self), err)]
    async fn delete_account(&self, account: &Uuid) -> Result<(), Report> {
        macro_db_client::macro_user::delete_macro_user(&self.db, account)
            .await
            .into_rootcause()
            .context("failed to delete macro user")?;
        Ok(())
    }
}
