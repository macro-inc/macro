//! The teammates control plane's one endpoint, `POST /internal/admin` on
//! agent_harness_service, as this environment's operator: the operator key
//! (`TEAMMATES_OPERATOR_KEY`, not the internal API key other services
//! share) at `AgentHarnessServiceUrl`. In a GitHub Actions run, the run's id
//! (`GITHUB_RUN_ID`) names the actor in the harness's audit log.

use std::time::Duration;

use macro_env_var::{env_vars, maybe_env_vars};
use macro_service_urls::AgentHarnessServiceUrl;
use reqwest::header::{HeaderMap, HeaderValue};
use teammates_control::domain::{AdminCommand, AdminError, AdminOutcome};
use teammates_control::wire::{GITHUB_RUN_HEADER, OPERATOR_KEY_HEADER};

env_vars! {
    struct TeammatesOperatorKey;
}

maybe_env_vars! {
    struct GithubRunId;
}

/// The control plane's endpoint.
pub struct ControlPlane {
    client: reqwest::Client,
    url: String,
    headers: HeaderMap,
}

impl ControlPlane {
    /// A client whose calls each take at most `timeout`.
    pub fn new(timeout: Duration) -> Result<Self, rootcause::Report> {
        let key = TeammatesOperatorKey::new()?;
        let mut key = HeaderValue::from_str(key.as_ref())
            .map_err(|_| rootcause::report!("TEAMMATES_OPERATOR_KEY is not a header value"))?;
        key.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(OPERATOR_KEY_HEADER, key);
        if let Some(run) = GithubRunId::new() {
            let run = HeaderValue::from_str(&run.to_string())
                .map_err(|_| rootcause::report!("GITHUB_RUN_ID is not a header value"))?;
            headers.insert(GITHUB_RUN_HEADER, run);
        }
        Ok(Self {
            client: reqwest::Client::builder().timeout(timeout).build()?,
            url: format!(
                "{}/internal/admin",
                AgentHarnessServiceUrl::new()?
                    .to_string()
                    .trim_end_matches('/')
            ),
            headers,
        })
    }

    /// Run one command. A refused command is its [`AdminError`].
    pub async fn run(&self, command: &AdminCommand) -> Result<AdminOutcome, rootcause::Report> {
        let mut headers = self.headers.clone();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(command)
            .send()
            .await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response.json().await?);
        }
        let body = response.bytes().await.unwrap_or_default();
        Err(match serde_json::from_slice::<AdminError>(&body) {
            Ok(error) => rootcause::report!("{}: {error}", error.kind()),
            Err(_) => rootcause::report!("the harness answered {status}"),
        })
    }
}
