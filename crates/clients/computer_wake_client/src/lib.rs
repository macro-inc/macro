//! Wakes the computer that runs an agent teammate, through the agent harness
//! service's internal route (`POST /internal/computers/agents/{user_id}/wake`),
//! for something the teammate must hear about. Asks only: it never waits for
//! the computer's macrod, and the teammate catches up once it runs again.

#[cfg(test)]
mod test;

use std::time::Duration;

use agent_harness_service_url::AgentHarnessServiceUrl;
use macro_auth::credential::INTERNAL_API_KEY_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::{Deserialize, Serialize};
use url::Url;

/// A restore takes about a second; the route answers once it is asked for or
/// done.
const WAKE_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// What a teammate is woken to hear about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum WakeCause {
    /// A message in a direct message or a thread it is in.
    ChannelMessage,
    /// A message that mentions it.
    Mention,
    /// Mail to its mailbox.
    MailReceived,
    /// Its payer, out of AI credits when it was refused, can spend again.
    UsageRestored,
}

/// What the wake found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::IntoStaticStr)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum AgentWakeOutcome {
    /// No live computer runs this user as its agent.
    NotAComputer,
    /// The computer was not hibernated.
    Awake,
    /// The computer was restored now.
    Woken,
    /// Its host has no room yet; it is woken once it has.
    Waiting,
}

/// A wake that didn't get an answer.
#[derive(Debug, thiserror::Error)]
pub enum WakeError {
    /// The base URL or key can't make a request.
    #[error("invalid agent harness client configuration: {0}")]
    Config(String),
    /// The request failed or timed out. Without its URL, which names the
    /// agent by email.
    #[error("agent harness wake request failed")]
    Request(#[source] reqwest::Error),
    /// The harness refused or failed it.
    #[error("agent harness answered {0}")]
    Status(reqwest::StatusCode),
}

/// Calls the agent harness service's wake route.
#[derive(Clone)]
pub struct ComputerWakeClient {
    client: reqwest::Client,
    base_url: Url,
    internal_key: HeaderValue,
}

/// The route's body.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WakeRequest {
    /// What the teammate is woken to hear about.
    pub cause: WakeCause,
}

/// The route's answer.
#[derive(Debug, Serialize, Deserialize)]
pub struct WakeResponse {
    /// What the wake found.
    pub outcome: AgentWakeOutcome,
}

impl ComputerWakeClient {
    /// A client for the harness at `url`, with the internal API key.
    pub fn new(url: &AgentHarnessServiceUrl, internal_api_key: &str) -> Result<Self, WakeError> {
        Self::with_base_url(url.as_ref(), internal_api_key)
    }

    /// A client for the harness at `base_url` (its root or gateway prefix).
    pub fn with_base_url(base_url: &str, internal_api_key: &str) -> Result<Self, WakeError> {
        let base_url = Url::parse(&format!("{}/", base_url.trim_end_matches('/')))
            .map_err(|error| WakeError::Config(error.to_string()))?;
        if internal_api_key.trim().is_empty() {
            return Err(WakeError::Config("internal API key is required".to_owned()));
        }
        let mut internal_key = HeaderValue::from_str(internal_api_key)
            .map_err(|error| WakeError::Config(error.to_string()))?;
        internal_key.set_sensitive(true);
        let client = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(WAKE_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| WakeError::Config(error.to_string()))?;
        Ok(Self {
            client,
            base_url,
            internal_key,
        })
    }

    /// Wake the computer that runs `agent`, for `cause`. Repeat calls within
    /// a few seconds share one wake.
    #[tracing::instrument(name = "computer_wake_client.wake_agent", skip_all, fields(cause = <&'static str>::from(cause), outcome = tracing::field::Empty), err)]
    pub async fn wake_agent(
        &self,
        agent: &MacroUserIdStr<'_>,
        cause: WakeCause,
    ) -> Result<AgentWakeOutcome, WakeError> {
        let mut url = self.base_url.clone();
        url.path_segments_mut()
            .map_err(|()| WakeError::Config("base URL can't take a path".to_owned()))?
            .pop_if_empty()
            .extend(["internal", "computers", "agents", agent.as_ref(), "wake"]);
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(url)
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.internal_key.clone())
            .json(&WakeRequest { cause })
            .send()
            .await
            .map_err(|error| WakeError::Request(error.without_url()))?;
        let status = response.status();
        if status != reqwest::StatusCode::ACCEPTED {
            return Err(WakeError::Status(status));
        }
        let WakeResponse { outcome } = response
            .json()
            .await
            .map_err(|error| WakeError::Request(error.without_url()))?;
        tracing::Span::current().record("outcome", <&'static str>::from(outcome));
        Ok(outcome)
    }
}
