//! Notification sent to an agent teammate's inviter when a release rollout
//! could not update the teammate's runtime and it needs them to know. An
//! update that applied writes nothing here: the teammate's own lifecycle log
//! shows it.
use super::*;

/// How a teammate's runtime update failed.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum TeammateRuntimeUpdateFailure {
    /// The update was undone: the teammate runs the version it ran before.
    RolledBack,
    /// The update failed and could not be undone.
    RollbackFailed,
    /// The update is stuck and waits for an operator.
    Held,
}

/// A release rollout could not update an agent teammate's runtime.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TeammateRuntimeUpdateFailedMetadata {
    /// The agent's computer.
    pub computer_id: Uuid,
    /// The agent teammate the update was for.
    pub agent: ComputerSetupAgent,
    /// The teammate runtime release it was updating to, such as `1.4.2`.
    pub version: String,
    /// How the update failed.
    pub outcome: TeammateRuntimeUpdateFailure,
}

impl Notification for TeammateRuntimeUpdateFailedMetadata {
    const TYPE_NAME: &'static str = "teammate_runtime_update_failed";
}

impl NotificationTitle for TeammateRuntimeUpdateFailedMetadata {
    fn format_title(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        let name = &self.agent.name;
        let version = &self.version;
        Ok(match self.outcome {
            TeammateRuntimeUpdateFailure::RolledBack => {
                format!("{name} couldn't update to {version} and stayed on its current version")
            }
            TeammateRuntimeUpdateFailure::RollbackFailed | TeammateRuntimeUpdateFailure::Held => {
                format!("{name} couldn't update to {version} and needs attention")
            }
        })
    }

    fn format_body(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        let name = &self.agent.name;
        Ok(match self.outcome {
            TeammateRuntimeUpdateFailure::RolledBack => {
                format!("Nothing changed: {name} keeps working as before.")
            }
            TeammateRuntimeUpdateFailure::RollbackFailed | TeammateRuntimeUpdateFailure::Held => {
                format!("{name} may not respond until this is fixed.")
            }
        })
    }
}

impl NotificationExtIos for TeammateRuntimeUpdateFailedMetadata {
    type NotifData = PushNotificationData;

    fn collapse_key(&self, _entity: &Entity<'_>) -> NotifCollapseKey {
        // One alert per teammate: a later failure replaces the earlier one.
        NotifCollapseKey::new(Self::TYPE_NAME).append(&self.computer_id.to_string())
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
