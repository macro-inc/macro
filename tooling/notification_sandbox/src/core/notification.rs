//! Sandbox notification models and pure payload/digest builders.

use std::collections::HashSet;

use email_formatting::EmailDigestNotification;
use entity_kind::EntityType;
use hmac::{Hmac, Mac};
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use model_notifications::{ChannelMessageSendMetadata, ChannelType, CommonChannelMetadata};
use notification_core::models::{
    Notification, NotificationExtEmail, NotificationExtIos, SendNotificationRequest,
    SendNotificationRequestBuilder, apple::APNSPushNotification,
    email_notification_digest::ports::DigestBatch, mobile::NotifCollapseKey,
    queue_message::EmailContent, rate_limit::RateLimitConfig, rate_limit::RateLimitKey,
};
use rootcause::{Report, report};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::core::{config::DEFAULT_SENDER_EMAIL, target::SigningSecret};

/// A minimal notification type for sandbox testing.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct SandboxNotification {
    pub(crate) inner: EmailDigestNotification,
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
        _notification_id: Uuid,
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
pub(crate) struct NeverMatchNotification;

impl Notification for NeverMatchNotification {
    const TYPE_NAME: &'static str = "__never__";
}

/// Build the sandbox channel-message notification request for `recipient`.
pub(crate) fn build_sandbox_notification_request(
    recipient: &MacroUserIdStr<'static>,
) -> Result<
    SendNotificationRequest<
        'static,
        ChannelMessageSendMetadata,
        <ChannelMessageSendMetadata as NotificationExtIos>::NotifData,
    >,
    Report,
> {
    let sender = MacroUserIdStr::try_from_email(DEFAULT_SENDER_EMAIL)
        .map_err(|err| report!("invalid sandbox sender email: {err}"))?;

    let request = SendNotificationRequestBuilder {
        notification_entity: EntityType::Channel.with_entity_string(Uuid::now_v7().to_string()),
        secondary_notification_entity: None,
        notification: ChannelMessageSendMetadata {
            sender: Some(sender),
            sender_display_name: None,
            message_content: "This is a message".to_owned(),
            message_id: Uuid::now_v7().to_string(),
            has_attachments: false,
            common: CommonChannelMetadata {
                channel_type: ChannelType::Public,
                channel_name: "test-channel-name".to_owned(),
            },
            sender_profile_picture_url: None,
        },
        sender_id: None,
        recipient_ids: HashSet::from([recipient.clone()]),
    }
    .into_request()
    .with_apns();

    Ok(request)
}

/// Build an email digest notification from a claimed batch using a pre-loaded signing secret.
pub(crate) fn build_digest_notification(
    batch: DigestBatch,
    signing_secret: &SigningSecret,
) -> Result<SandboxNotification, Report> {
    let hmac_key = Hmac::<sha2::Sha256>::new_from_slice(signing_secret.as_bytes())
        .map_err(|_| report!("failed to initialize URL signing HMAC"))?;

    Ok(SandboxNotification {
        inner: EmailDigestNotification::new_from_digest_batch(batch, Environment::Local, hmac_key)?,
    })
}
