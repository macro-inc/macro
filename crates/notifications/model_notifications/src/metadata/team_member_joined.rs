//! Notification sent to team administrators when a member joins.
use super::*;
use notification_core::models::TEAM_MEMBER_JOINED_EVENT_TYPE;

/// How a new member joined a team.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub enum TeamMemberJoinMethod {
    /// The member accepted a direct invitation.
    InviteAccepted,
    /// The member joined through a matching email domain.
    DomainAutoJoin,
    /// The member used an invite link.
    InviteLink,
    /// A team agent joined.
    TeamAgent,
}

/// A new member joined a team the recipient administers.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeamMemberJoinedMetadata {
    /// The team the member joined.
    pub team_id: Uuid,
    /// The team's display name.
    pub team_name: String,
    /// The new member's Macro user identifier.
    #[schema(value_type = String)]
    pub member_id: MacroUserIdStr<'static>,
    /// The new member's display name, when available.
    #[schema(required = true)]
    pub member_name: Option<String>,
    /// How the member joined.
    pub join_method: TeamMemberJoinMethod,
}

impl Notification for TeamMemberJoinedMetadata {
    const TYPE_NAME: &'static str = TEAM_MEMBER_JOINED_EVENT_TYPE;
}

impl NotificationTitle for TeamMemberJoinedMetadata {
    fn format_title(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        let member = self
            .member_name
            .as_deref()
            .unwrap_or(match self.join_method {
                TeamMemberJoinMethod::TeamAgent => "A team agent",
                _ => "A new member",
            });
        Ok(format!("{member} joined {}", self.team_name))
    }

    fn format_body(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        Ok(match self.join_method {
            TeamMemberJoinMethod::InviteAccepted => "Accepted a team invitation",
            TeamMemberJoinMethod::DomainAutoJoin => "Joined automatically by email domain",
            TeamMemberJoinMethod::InviteLink => "Joined using a team invite link",
            TeamMemberJoinMethod::TeamAgent => "Added as a team agent",
        }
        .to_string())
    }
}

impl NotificationExtIos for TeamMemberJoinedMetadata {
    type NotifData = PushNotificationData;

    fn collapse_key(&self, _entity: &Entity<'_>) -> NotifCollapseKey {
        // The latest banner for this membership supersedes an earlier one.
        // Each join keeps its own notification record in the team's inbox stack.
        NotifCollapseKey::new(Self::TYPE_NAME)
            .append(&self.team_id.to_string())
            .append(self.member_id.as_ref())
    }

    fn as_apns<'a>(
        &self,
        sender_id: Option<MacroUserIdStr<'a>>,
        _entity: &Entity<'_>,
        notification_id: Uuid,
    ) -> Option<APNSPushNotification<Self::NotifData>> {
        alert_apns(self, sender_id, notification_id, None).ok()
    }
}
