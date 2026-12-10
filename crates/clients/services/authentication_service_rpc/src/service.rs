//! The internal API as Rust traits: what the authentication service
//! implements (served by [`crate::server`]) and what the client implements
//! ([`crate::client::AuthRpcClient`]). One trait per gRPC service.

use std::future::Future;

use crate::api::{
    AgentEnrollment, CompletedMicrosoftGrant, ComputerId, EnrollmentGeneration, FusionAuthUserId,
    GithubLink, GoogleAccessToken, IdentityProviderName, InboxGrantRelocation, LinkedEmail,
    MacroUserIdStr, MicrosoftAccessToken, MicrosoftGrantBinding, ReleasedMicrosoftGrant,
    StripeCustomerId, SubscriptionPeriod, SubscriptionScope,
};
use crate::errors::CallError;

/// Access tokens of the accounts users linked.
pub trait ProviderTokens: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// A fresh Gmail access token for `fusionauth_user_id`'s linked Google
    /// account `email`. `NotFound` when there is no such link,
    /// `Forbidden` when Google refuses the grant.
    fn google_access_token(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        email: LinkedEmail,
    ) -> impl Future<Output = Result<GoogleAccessToken, Self::Error>> + Send;

    /// An Outlook token for `binding`, refreshed first when
    /// `force_refresh`. `ReauthorizationRequired` when the grant is gone,
    /// `NotFound` where Outlook is not configured, `Unavailable` otherwise.
    fn microsoft_access_token(
        &self,
        binding: MicrosoftGrantBinding,
        force_refresh: bool,
    ) -> impl Future<Output = Result<MicrosoftAccessToken, Self::Error>> + Send;

    /// An Outlook token only for cleaning up the frozen inbox of `binding`;
    /// never for an active or superseded one.
    fn microsoft_disconnect_token(
        &self,
        binding: MicrosoftGrantBinding,
    ) -> impl Future<Output = Result<MicrosoftAccessToken, Self::Error>> + Send;

    /// Where `user`'s GitHub link stands. `Unavailable` when GitHub could
    /// not say.
    fn github_link(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<GithubLink, Self::Error>> + Send;
}

/// Changes to the accounts users linked and the grants behind them.
pub trait AccountLinks: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Unlink `fusionauth_user_id` from `provider` for `linked_email`.
    /// `NotFound` when the provider is not configured.
    fn remove_link(
        &self,
        fusionauth_user_id: FusionAuthUserId,
        linked_email: LinkedEmail,
        provider: IdentityProviderName,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Unlink `user`'s GitHub account, as the user would from settings,
    /// when its link is still `link_id`. Succeeds without deleting anything
    /// when there is no link or the user linked again since, so a retry
    /// never deletes a replacement link.
    fn delete_github_link(
        &self,
        user: MacroUserIdStr<'static>,
        link_id: uuid::Uuid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The grant attempt `attempt_id` of `owner` produced. `Forbidden` when
    /// the attempt is not `owner`'s or not complete.
    fn completed_microsoft_grant(
        &self,
        attempt_id: uuid::Uuid,
        owner: uuid::Uuid,
    ) -> impl Future<Output = Result<CompletedMicrosoftGrant, Self::Error>> + Send;

    /// Revoke exactly `grant`, without touching a replacement of it.
    fn revoke_microsoft_grant(
        &self,
        grant: ReleasedMicrosoftGrant,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Provision a dedicated, deactivated FusionAuth user for a shared
    /// mailbox and move the mailbox's Google grant onto it; the user's id.
    fn relocate_inbox_grant(
        &self,
        relocation: InboxGrantRelocation,
    ) -> impl Future<Output = Result<FusionAuthUserId, Self::Error>> + Send;

    /// Delete the dedicated user of a torn down shared mailbox. `Conflict`
    /// for an active user: only deactivated mailbox users are deleted.
    /// Succeeds when it is already gone.
    fn delete_inbox_grant_user(
        &self,
        fusionauth_user_id: FusionAuthUserId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}

/// AI usage billing, which the authentication service settles with Stripe.
pub trait AiBilling: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Settle the AI usage of `user`'s payer: apply prepaid credits to
    /// usage past the allowance and collect chargeable overage. A declined
    /// card is not an error here; the payer's billing shows it.
    fn settle(
        &self,
        user: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// The current period of `customer`'s non-canceled subscription in
    /// `scope`, preferring an active or trialing one; `None` when there is
    /// none.
    fn subscription_period(
        &self,
        customer: StripeCustomerId,
        scope: SubscriptionScope,
    ) -> impl Future<Output = Result<Option<SubscriptionPeriod>, Self::Error>> + Send;
}

/// Operator actions for agent teammates and the computers they run on.
pub trait TeamAgentOperations: Send + Sync + 'static {
    /// Why a request failed.
    type Error: CallError;

    /// Complete a removal. Safe to repeat. Returns `NotFound` if the team
    /// has neither the agent's seat nor its computer.
    fn finish_agent_removal(
        &self,
        team_id: uuid::Uuid,
        agent: MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Mint credentials for a new guest. `None` if it runs no agent.
    fn issue_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> impl Future<Output = Result<Option<AgentEnrollment>, Self::Error>> + Send;

    /// Mint credentials for a running guest, keeping its old key until the
    /// guest reports online with the new one. `None` if it runs no agent.
    fn redeliver_agent_enrollment(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> impl Future<Output = Result<Option<AgentEnrollment>, Self::Error>> + Send;
}
