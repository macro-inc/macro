//! Who manages an agent teammate's connections: the person who invited it,
//! while they are on its team. Nobody else, the teammate included.

use integrations_inbound::managed::ManagedAccounts;
use macro_user_id::user_id::MacroUserIdStr;
use std::future::Future;
use std::pin::Pin;
use team_agents_core::models::TeamAgentManager;
use team_agents_core::ports::TeamAgentManagers;

/// [`ManagedAccounts`] over `team_agents`.
pub struct TeammateOwners<Managers>(pub Managers);

impl<Managers: TeamAgentManagers> ManagedAccounts for TeammateOwners<Managers> {
    fn manages<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async move {
            let current = self
                .0
                .manager(account)
                .await
                .map_err(|error| rootcause::report!("could not read a teammate: {error}"))?;
            Ok(matches!(current, TeamAgentManager::ManagedBy(owner) if owner == *manager))
        })
    }

    fn managed_by<'a>(
        &'a self,
        manager: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Vec<MacroUserIdStr<'static>>, rootcause::Report>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            self.0.managed_by(manager).await.map_err(|error| {
                rootcause::report!("could not list a manager's teammates: {error}")
            })
        })
    }

    fn is_managed<'a>(
        &'a self,
        account: &'a MacroUserIdStr<'static>,
    ) -> Pin<Box<dyn Future<Output = Result<bool, rootcause::Report>> + Send + 'a>> {
        Box::pin(async move {
            let current = self
                .0
                .manager(account)
                .await
                .map_err(|error| rootcause::report!("could not read a teammate: {error}"))?;
            Ok(current != TeamAgentManager::NotATeammate)
        })
    }
}
