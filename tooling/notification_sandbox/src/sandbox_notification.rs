use email_formatting::EmailDigestNotification;
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::apple::APNSPushNotification;
use notification_core::models::mobile::NotifCollapseKey;
use notification_core::models::queue_message::EmailContent;
use serde::{Deserialize, Serialize};
use {
    notification_core::models::Notification, notification_core::models::NotificationExtEmail,
    notification_core::models::NotificationExtIos,
};
use {
    notification_core::models::rate_limit::RateLimitConfig,
    notification_core::models::rate_limit::RateLimitKey,
};

/// A minimal notification type for sandbox testing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxNotification {
    /// A test message.
    pub inner: EmailDigestNotification,
}

impl Notification for SandboxNotification {
    const TYPE_NAME: &'static str = "email-digest-notification";
}

impl NotificationExtIos for SandboxNotification {
    type NotifData = SandboxNotification;

    fn collapse_key(&self, _entity: &entity_kind::Entity<'_>) -> NotifCollapseKey {
        NotifCollapseKey::new("sandbox")
    }

    fn as_apns<'a>(
        &self,
        _sender_id: Option<MacroUserIdStr<'a>>,
        _entity: &entity_kind::Entity<'_>,
        _notification_id: uuid::Uuid,
    ) -> Option<APNSPushNotification<Self::NotifData>> {
        Some(APNSPushNotification {
            aps: Default::default(),
            push_notification_data: self.clone(),
        })
    }
}

impl NotificationExtEmail for SandboxNotification {
    fn format_email(&self) -> EmailContent {
        self.inner.format_email()
    }

    fn rate_limit_config() -> RateLimitConfig {
        RateLimitConfig::new(u64::MAX, std::time::Duration::from_secs(3600))
    }

    fn rate_limit_key(&self) -> RateLimitKey {
        RateLimitKey::from_str_hashed(&"sandbox")
    }
}

/// A notification type that will never match any real notification.
/// Used to create block/invite lists where nothing matches.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NeverMatchNotification;

impl Notification for NeverMatchNotification {
    const TYPE_NAME: &'static str = "__never__";
}
