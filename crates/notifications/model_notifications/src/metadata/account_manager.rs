//! Notice to a person that an agent was approved to manage their account,
//! claimed that access, or used it for the first time.
use super::*;
use std::time::Duration;
use {
    notification_core::models::NotificationExtEmail, notification_core::models::RateLimitConfig,
    notification_core::models::RateLimitKey,
    notification_core::models::queue_message::EmailContent,
};

/// What happened to the grant.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountManagerNoticeStage {
    /// The request was approved; the agent can now claim access.
    Approved,
    /// The agent claimed access to the account.
    Claimed,
    /// The agent acted on the account for the first time.
    FirstUsed,
}

/// Tells the managed person what an account manager grant on their account
/// just did. Sent once per grant and stage, in-app and by email; the sender is
/// the agent.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AccountManagerNoticeMetadata {
    /// The grant.
    pub grant_id: Uuid,
    /// What happened.
    pub stage: AccountManagerNoticeStage,
    /// The agent's display name when the notice was sent, if it has one.
    #[serde(default)]
    pub manager_name: Option<String>,
    /// Where the person reviews and revokes access (Settings, Account
    /// Managers), linked from the email.
    #[serde(default)]
    pub settings_url: Option<String>,
}

impl AccountManagerNoticeMetadata {
    fn manager(&self) -> &str {
        self.manager_name
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("An agent")
    }
}

impl Notification for AccountManagerNoticeMetadata {
    const TYPE_NAME: &'static str = notification_core::models::ACCOUNT_MANAGER_NOTICE_EVENT_TYPE;
}

impl NotificationTitle for AccountManagerNoticeMetadata {
    fn format_title(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        let manager = self.manager();
        Ok(match self.stage {
            AccountManagerNoticeStage::Approved => {
                format!("{manager} was approved to manage your account")
            }
            AccountManagerNoticeStage::Claimed => {
                format!("{manager} now has access to your account")
            }
            AccountManagerNoticeStage::FirstUsed => {
                format!("{manager} started acting on your account")
            }
        })
    }

    fn format_body(&self, _sender_id: Option<MacroUserIdStr<'_>>) -> Result<String, Report> {
        Ok(match self.stage {
            AccountManagerNoticeStage::Approved => {
                "It can claim access once. Review or revoke it in Settings, Account Managers."
            }
            AccountManagerNoticeStage::Claimed | AccountManagerNoticeStage::FirstUsed => {
                "See what it does, or revoke it, in Settings, Account Managers."
            }
        }
        .to_owned())
    }
}

impl NotificationExtIos for AccountManagerNoticeMetadata {
    type NotifData = PushNotificationData;

    fn collapse_key(&self, _entity: &Entity<'_>) -> NotifCollapseKey {
        // One banner per grant: a later stage replaces the earlier one.
        NotifCollapseKey::new(Self::TYPE_NAME).append(&self.grant_id.to_string())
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

impl NotificationExtEmail for AccountManagerNoticeMetadata {
    fn format_email(&self) -> EmailContent {
        let title = self
            .format_title(None)
            .unwrap_or_else(|_| "An agent can manage your account".to_owned());
        let body = self.format_body(None).unwrap_or_default();
        let link = self
            .settings_url
            .as_deref()
            .map(|url| {
                format!(
                    r#"<p><a href="{}">Review account managers</a></p>"#,
                    html_escape::encode_double_quoted_attribute(url)
                )
            })
            .unwrap_or_default();
        let mut email = EmailContent::new(
            title.replace(['\r', '\n'], " "),
            format!(
                "<p>{}</p><p>{}</p>{link}<p>If you didn't expect this, revoke the access and \
                 secure your account.</p>",
                html_escape::encode_text(&title),
                html_escape::encode_text(&body),
            ),
        );
        email.text = Some(format!(
            "{title}\n\n{body}\n{}\nIf you didn't expect this, revoke the access and secure your \
             account.",
            self.settings_url.as_deref().unwrap_or_default(),
        ));
        email
    }

    fn rate_limit_config() -> RateLimitConfig {
        // One email per grant and stage, however often the notice is retried.
        RateLimitConfig {
            max_count: 1,
            window: Duration::from_hours(24 * 365),
        }
    }

    fn rate_limit_key(&self) -> RateLimitKey {
        RateLimitKey::builder(&Self::TYPE_NAME)
            .append(&self.grant_id.to_string())
            .append(&self.stage_name())
            .finish()
    }
}

impl AccountManagerNoticeMetadata {
    fn stage_name(&self) -> &'static str {
        match self.stage {
            AccountManagerNoticeStage::Approved => "approved",
            AccountManagerNoticeStage::Claimed => "claimed",
            AccountManagerNoticeStage::FirstUsed => "first_used",
        }
    }
}
