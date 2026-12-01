//! An artifact asks its owner to share data.
use super::*;

/// An editor of the recipient's artifact, or an agent, added or changed
/// shared reads that wait for the recipient, its owner, to approve them.
/// Nothing is shared until they do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSharedReadWaitingMetadata {
    /// The artifact's name.
    pub artifact_name: String,
    /// The names of the reads that wait.
    pub reads: Vec<String>,
    /// Who the notice is from when it has no sender: the owner's own agent,
    /// which the inbox would not tell the owner about as the owner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_display_name: Option<String>,
}
impl Notification for ArtifactSharedReadWaitingMetadata {
    const TYPE_NAME: &'static str = "artifact_shared_read_waiting";
}
impl NotificationTitle for ArtifactSharedReadWaitingMetadata {
    fn format_title(&self, sender: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        let sender = comment_sender_label(sender, self.sender_display_name.as_deref());
        Ok(format!(
            "{sender} asked to share data through {}",
            self.artifact_name
        ))
    }
    fn format_body(&self, _sender: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        Ok(match self.reads.as_slice() {
            [one] => format!("{one} waits for your approval."),
            reads => format!("{} reads wait for your approval.", reads.len()),
        })
    }
}
impl NotificationExtIos for ArtifactSharedReadWaitingMetadata {
    type NotifData = PushNotificationData;
    fn collapse_key(&self, entity: &Entity<'_>) -> NotifCollapseKey {
        NotifCollapseKey::new(Self::TYPE_NAME).append(&entity.entity_id)
    }
    fn as_apns<'a>(
        &self,
        sender: Option<MacroUserIdStr<'a>>,
        _entity: &Entity<'_>,
        id: Uuid,
    ) -> Option<APNSPushNotification<Self::NotifData>> {
        alert_apns(self, sender, id, None).ok()
    }
}
