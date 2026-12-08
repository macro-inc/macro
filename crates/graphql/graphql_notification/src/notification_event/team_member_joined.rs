//! GraphQL output for a team member joining.

use async_graphql::{Enum, ID, SimpleObject};
use model_notifications::{TeamMemberJoinMethod, TeamMemberJoinedMetadata};

/// How a new member joined a team.
#[derive(Clone, Copy, Debug, Eq, Enum, PartialEq)]
#[graphql(name = "TeamMemberJoinMethod")]
enum GraphqlTeamMemberJoinMethod {
    /// The member accepted a direct invitation.
    InviteAccepted,
    /// The member joined through a matching email domain.
    DomainAutoJoin,
    /// The member used an invite link.
    InviteLink,
    /// A team agent joined.
    TeamAgent,
}

impl From<TeamMemberJoinMethod> for GraphqlTeamMemberJoinMethod {
    fn from(value: TeamMemberJoinMethod) -> Self {
        match value {
            TeamMemberJoinMethod::InviteAccepted => Self::InviteAccepted,
            TeamMemberJoinMethod::DomainAutoJoin => Self::DomainAutoJoin,
            TeamMemberJoinMethod::InviteLink => Self::InviteLink,
            TeamMemberJoinMethod::TeamAgent => Self::TeamAgent,
        }
    }
}

/// Metadata for a new member joining the recipient's team.
#[derive(SimpleObject)]
pub struct GraphqlTeamMemberJoinedMetadata {
    /// The team the member joined.
    team_id: ID,
    /// The team's display name.
    team_name: String,
    /// The new member's Macro user identifier.
    member_id: ID,
    /// The new member's display name, when available.
    member_name: Option<String>,
    /// How the member joined.
    join_method: GraphqlTeamMemberJoinMethod,
}

impl From<TeamMemberJoinedMetadata> for GraphqlTeamMemberJoinedMetadata {
    fn from(value: TeamMemberJoinedMetadata) -> Self {
        Self {
            team_id: ID(value.team_id.to_string()),
            team_name: value.team_name,
            member_id: ID(value.member_id.into()),
            member_name: value.member_name,
            join_method: value.join_method.into(),
        }
    }
}
