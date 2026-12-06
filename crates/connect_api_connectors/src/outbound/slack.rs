//! Slack's Web API for the `slack` API connector: every method is a form POST
//! to `/api/<method>` that answers 200 with `ok: false` on failure. Errors
//! read like Drive's, so `ToolError` treats them the same.
//! <https://docs.slack.dev/apis/web-api/>

use std::time::Duration;

use reqwest::{StatusCode, header};
use serde_json::Value;
use url::Url;

use super::google_drive::DriveError;
use connect_core::outbound::{
    vendor,
    vendor::{VendorFailure, retry_transient},
};

const SERVICE: &str = "Slack Web API";

/// The `error` values that mean the token is no good: refresh or reconnect.
const TOKEN_ERRORS: &[&str] = &[
    "not_authed",
    "invalid_auth",
    "token_revoked",
    "token_expired",
    "account_inactive",
];

/// The `error` values that mean a bot token is dead for good: the app was
/// uninstalled from the workspace, or its token revoked.
const BOT_GONE_ERRORS: &[&str] = &["token_revoked", "invalid_auth", "account_inactive"];

/// The methods the connector calls that only read: one Slack failed is safe
/// to send again. Every other method is sent once.
const READ_METHODS: &[&str] = &[
    "assistant.search.context",
    "search.messages",
    "conversations.list",
    "users.conversations",
    "conversations.info",
    "conversations.history",
    "conversations.replies",
    "chat.getPermalink",
    "users.list",
    "users.info",
    "users.lookupByEmail",
];

/// Why a Home wasn't published. Never carries the token.
#[derive(Debug, thiserror::Error)]
pub enum PublishError {
    /// The bot's token is dead: forget it.
    #[error("Slack says the bot token is dead")]
    BotGone,
    #[error("{0}")]
    Failed(String),
}

#[derive(Clone)]
pub struct SlackApi {
    http: reqwest::Client,
    base_url: Url,
}

impl SlackApi {
    pub fn new() -> Result<Self, reqwest::Error> {
        Self::with_base_url(Url::parse("https://slack.com").expect("static URL"))
    }

    /// Slack on another host: what a test mocks. Methods stay at `/api/<method>`.
    pub fn with_base_url(base_url: Url) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(60))
            .user_agent(connect_core::outbound::USER_AGENT)
            .build()?;
        Ok(Self { http, base_url })
    }

    /// Calls `method` with `fields` as its form body and returns Slack's
    /// answer, `ok` and all.
    pub async fn call(
        &self,
        token: &str,
        method: &str,
        fields: &[(&str, String)],
    ) -> Result<Value, DriveError> {
        let (status, body) = self.send(token, method, fields).await?;
        if body["ok"].as_bool() == Some(true) {
            return Ok(body);
        }
        let error = body["error"].as_str().unwrap_or("unknown_error");
        if TOKEN_ERRORS.contains(&error) {
            return Err(DriveError::Unauthorized);
        }
        let message = match body["needed"].as_str() {
            Some(needed) => format!("{error} (needs scope {needed}; reconnect Slack)"),
            None => error.to_owned(),
        };
        Err(DriveError::Api {
            service: SERVICE,
            status: status.as_u16(),
            message,
        })
    }

    /// Publishes `view` as the App Home of Slack user `user_id`, with the
    /// workspace's bot token.
    /// <https://docs.slack.dev/reference/methods/views.publish>
    pub async fn publish_home(
        &self,
        bot_token: &str,
        user_id: &str,
        view: &Value,
    ) -> Result<(), PublishError> {
        let fields = [("user_id", user_id.to_owned()), ("view", view.to_string())];
        let (status, body) = match self.send(bot_token, "views.publish", &fields).await {
            Ok(answer) => answer,
            Err(error) => return Err(PublishError::Failed(drive_error_text(&error))),
        };
        if body["ok"].as_bool() == Some(true) {
            return Ok(());
        }
        let error = body["error"].as_str().unwrap_or("unknown_error");
        if BOT_GONE_ERRORS.contains(&error) {
            return Err(PublishError::BotGone);
        }
        Err(PublishError::Failed(format!(
            "{SERVICE} returned {}: {error}",
            status.as_u16()
        )))
    }

    /// Posts one method call and returns the status and JSON body, with 401,
    /// 429 and Slack failing already turned into errors. A read is sent again
    /// while Slack fails, but not when it rate limits: its `Retry-After` is
    /// tens of seconds, past any retry here.
    async fn send(
        &self,
        token: &str,
        method: &str,
        fields: &[(&str, String)],
    ) -> Result<(StatusCode, Value), DriveError> {
        if !READ_METHODS.contains(&method) {
            return self.send_once(token, method, fields).await;
        }
        retry_transient(
            || self.send_once(token, method, fields),
            |error| {
                error.failure().is_transient()
                    && !matches!(error, DriveError::Api { status: 429, .. })
            },
        )
        .await
        .0
    }

    async fn send_once(
        &self,
        token: &str,
        method: &str,
        fields: &[(&str, String)],
    ) -> Result<(StatusCode, Value), DriveError> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| DriveError::Transport {
                service: SERVICE,
                failure: VendorFailure::Final,
            })?
            .pop_if_empty()
            .extend(["api", method]);
        let transport = |error: reqwest::Error| DriveError::transport(SERVICE, &error);
        let response = self
            .http
            .post(url)
            .bearer_auth(token)
            .form(fields)
            .send()
            .await
            .map_err(transport)?;
        let status = response.status();
        if status == StatusCode::TOO_MANY_REQUESTS {
            let wait = response
                .headers()
                .get(header::RETRY_AFTER)
                .and_then(|value| value.to_str().ok())
                .unwrap_or("60")
                .to_owned();
            return Err(DriveError::Api {
                service: SERVICE,
                status: status.as_u16(),
                message: format!("rate limited by Slack; try again in {wait} seconds"),
            });
        }
        if status == StatusCode::UNAUTHORIZED {
            return Err(DriveError::Unauthorized);
        }
        if vendor::of_response(&response) == Some(VendorFailure::Transient) {
            let body: Value = response.json().await.unwrap_or(Value::Null);
            return Err(DriveError::Api {
                service: SERVICE,
                status: status.as_u16(),
                message: body["error"].as_str().unwrap_or("no message").to_owned(),
            });
        }
        let body: Value = response.json().await.map_err(transport)?;
        Ok((status, body))
    }
}

fn drive_error_text(error: &DriveError) -> String {
    match error {
        DriveError::Unauthorized => format!("{SERVICE} returned 401"),
        DriveError::Api {
            service,
            status,
            message,
        } => format!("{service} returned {status}: {message}"),
        DriveError::Transport { service, .. } => format!("Couldn't reach the {service}"),
    }
}
