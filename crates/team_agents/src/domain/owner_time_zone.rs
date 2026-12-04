//! An agent teammate's read of its owner's time zone, with its own key: the
//! zone a time its owner gives means, and the owner's day. The owner is the
//! person the agent takes orders from, as the teammate runtime decides it:
//! its inviter while they are on its team ([`TeamAgentManagers`]), else the
//! team's owner ([`TeamOwners`]). The zone is calendar_events' one answer
//! for a person ([`PersonTimeZones`]): the default they set in calendar
//! settings, else their primary calendar's, else none. The agent never
//! writes it; only its owner sets it.

use std::future::Future;

use calendar_events::domain::time_zone::{ResolvedTimeZone, TimeZoneSource};
use entity_access::domain::models::{EntityAccessReceipt, MemberTeamRole};
use feature_flags::FeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;

use super::models::{TeamAgentError, TeamAgentManager};
use super::ports::{TeamAgentManagers, TeamAgentRepository};
use super::service::{acting_user, team_id};

#[cfg(test)]
mod test;

/// The owner's time zone, as the agent reads it: calendar settings' answer
/// without the owner's own prompt switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "camelCase")]
pub struct OwnerTimeZone {
    /// Their zone and where it came from; absent while neither their
    /// setting nor a primary calendar names one.
    pub time_zone: Option<ResolvedTimeZone>,
}

/// A person's time zone, as every Macro reader resolves it.
pub trait PersonTimeZones: Send + Sync + 'static {
    /// `person`'s zone, or `None` when Macro knows none.
    fn time_zone(
        &self,
        person: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<ResolvedTimeZone>, TeamAgentError>> + Send;
}

/// A team's owner.
pub trait TeamOwners: Send + Sync + 'static {
    /// The owner of the receipt's team.
    fn team_owner(
        &self,
        receipt: &EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<MacroUserIdStr<'static>, TeamAgentError>> + Send;
}

/// An agent teammate's read of its owner's time zone.
pub trait TeamAgentOwnerTimeZoneReads: Send + Sync + 'static {
    /// The calling agent's owner's zone. Only its own owner: `NotFound` for
    /// an account that isn't an agent of the receipt's team.
    fn owner_time_zone(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> impl Future<Output = Result<OwnerTimeZone, TeamAgentError>> + Send;
}

/// [`TeamAgentOwnerTimeZoneReads`] over its ports.
pub struct AgentOwnerTimeZones<Repository, Teams, Creators, Flags, Zones> {
    repository: Repository,
    teams: Teams,
    creators: Creators,
    flags: Option<Flags>,
    zones: Zones,
}

impl<Repository, Teams, Creators, Flags, Zones>
    AgentOwnerTimeZones<Repository, Teams, Creators, Flags, Zones>
{
    /// Without `flags`, every read is refused, like the rest of agent
    /// teammates. `creators` answers whose rollout the agent follows.
    pub fn new(
        repository: Repository,
        teams: Teams,
        creators: Creators,
        flags: Option<Flags>,
        zones: Zones,
    ) -> Self {
        Self {
            repository,
            teams,
            creators,
            flags,
            zones,
        }
    }
}

impl<Repository, Teams, Creators, Flags, Zones> TeamAgentOwnerTimeZoneReads
    for AgentOwnerTimeZones<Repository, Teams, Creators, Flags, Zones>
where
    Repository: TeamAgentRepository + TeamAgentManagers,
    Teams: TeamOwners,
    Creators: agent_credentials::AgentCreators + 'static,
    Flags: FeatureFlags + 'static,
    Zones: PersonTimeZones,
{
    /// Authorized as the agent's own profile edit: the acting user must be
    /// an agent of the receipt's team, and the rollout is its creator's.
    #[tracing::instrument(
        name = "team_agents.owner_time_zone",
        skip_all,
        fields(
            team_id = %receipt.entity().entity_id,
            agent_user_id = tracing::field::Empty,
            owner = tracing::field::Empty,
            time_zone_source = tracing::field::Empty,
        ),
        err
    )]
    async fn owner_time_zone(
        &self,
        receipt: EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<OwnerTimeZone, TeamAgentError> {
        let agent = acting_user(&receipt)?;
        let team_id = team_id(&receipt)?;
        let span = tracing::Span::current();
        span.record(
            "agent_user_id",
            tracing::field::display(agent_credentials::telemetry_id(agent.as_ref())),
        );

        self.repository
            .get(&agent)
            .await
            .map_err(TeamAgentError::internal)?
            .filter(|record| record.team_id == team_id)
            .ok_or(TeamAgentError::NotFound)?;
        if !agent_credentials::agent_teammates_enabled(&self.creators, self.flags.as_ref(), &agent)
            .await
        {
            return Err(TeamAgentError::NotEnabled);
        }

        // The teammate runtime's rule for who gives orders: the inviter
        // while they are on the team, else the team's owner.
        let manager = self
            .repository
            .manager(&agent)
            .await
            .map_err(TeamAgentError::internal)?;
        let owner = match manager {
            TeamAgentManager::ManagedBy(inviter) => {
                span.record("owner", "inviter");
                inviter
            }
            TeamAgentManager::Unmanaged => {
                span.record("owner", "team_owner");
                self.teams.team_owner(&receipt).await?
            }
            TeamAgentManager::NotATeammate => return Err(TeamAgentError::NotFound),
        };

        let time_zone = self.zones.time_zone(&owner).await?;
        span.record(
            "time_zone_source",
            match time_zone.map(|zone| zone.source) {
                Some(TimeZoneSource::Setting) => "setting",
                Some(TimeZoneSource::PrimaryCalendar) => "primary_calendar",
                None => "none",
            },
        );
        Ok(OwnerTimeZone { time_zone })
    }
}
