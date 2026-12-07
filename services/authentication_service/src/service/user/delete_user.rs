//! Fail-closed ordering for the durable part of account deletion.

use std::collections::HashSet;

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Owning services and persistence needed to remove an account.
pub trait UserDeletionGateway: Send + Sync {
    /// Stop future scheduled work before tearing down sessions.
    fn delete_scheduled_actions(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete sessions through the harness so live resources are released first.
    fn delete_agent_sessions(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Remove and revoke every app and server the user connected, through
    /// the connectors: their rows would cascade with the profile, but the
    /// grants behind them would stay alive with the connector service and
    /// the apps.
    fn delete_connections(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete an agent teammate's email mailbox and its mail through
    /// email_service; anyone without one is done.
    fn delete_agent_mailbox(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete the teams the user owns and leave the rest through the teams
    /// service, so subscriptions, member roles, and team events are handled
    /// instead of the membership silently cascading away with the profile.
    fn leave_teams(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete documents, chats, and projects through their owning service.
    fn delete_items(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete the profile's onboarding-flow row. It is keyed by the profile id
    /// with no foreign key to the profile, so it would otherwise outlive it.
    fn delete_onboarding(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Drop the user's contact lists and remove them from everyone else's.
    /// Queued before the profile is deleted, because a retry after that no
    /// longer lists the profile.
    fn delete_contacts(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete the profile only after all owning services have succeeded.
    fn delete_profile(
        &self,
        user: &MacroUserIdStr<'static>,
        account: &Uuid,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete the account's billing customer once every profile is gone and
    /// before the account row that remembers the customer, so a failure here
    /// is retried instead of orphaning the customer. Deleting the customer
    /// also cancels any subscription it still has, so this must run after the
    /// team subscription has been handled through `leave_teams`.
    fn delete_billing_customer(
        &self,
        account: &Uuid,
    ) -> impl Future<Output = Result<(), Report>> + Send;
    /// Delete the account only after all profiles have been cleaned up.
    fn delete_account(&self, account: &Uuid) -> impl Future<Output = Result<(), Report>> + Send;
}

/// Cleanup is retryable: failures preserve the profile/account and never fall
/// through to a cascading delete. Callers must await this and report failure.
///
/// Each completed step is logged so a failed or retried deletion can be traced
/// to the exact step it reached.
#[tracing::instrument(skip(gateway, users), fields(profile_count = users.len()), err)]
pub async fn delete_user_data(
    gateway: &impl UserDeletionGateway,
    account: &Uuid,
    users: &[MacroUserIdStr<'static>],
) -> Result<(), Report> {
    // Two stored profiles whose ids differ only in case share one canonical
    // id, and deleting it removes both rows, so each canonical id runs once.
    let mut deleted = HashSet::new();
    for user in users {
        if !deleted.insert(user.as_ref()) {
            continue;
        }
        gateway.delete_scheduled_actions(user).await?;
        tracing::info!(%user, "deleted scheduled actions");
        gateway.delete_agent_sessions(user).await?;
        tracing::info!(%user, "deleted agent sessions");
        gateway.delete_connections(user).await?;
        tracing::info!(%user, "removed connections");
        gateway.delete_agent_mailbox(user).await?;
        tracing::info!("deleted agent mailbox");
        gateway.leave_teams(user).await?;
        tracing::info!(%user, "left and cleaned up teams");
        gateway.delete_items(user).await?;
        tracing::info!(%user, "deleted documents, chats, and projects");
        gateway.delete_onboarding(user).await?;
        tracing::info!(%user, "deleted onboarding state");
        gateway.delete_contacts(user).await?;
        tracing::info!(%user, "queued contacts deletion");
        gateway.delete_profile(user, account).await?;
        tracing::info!(%user, "deleted user profile");
    }
    gateway.delete_billing_customer(account).await?;
    tracing::info!("deleted billing customer");
    gateway.delete_account(account).await?;
    tracing::info!("deleted account");
    Ok(())
}
