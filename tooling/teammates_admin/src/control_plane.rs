//! The teammates control plane's one endpoint, `POST /internal/admin` on
//! agent_harness_service, as this environment's operator: the operator key
//! (`TEAMMATES_OPERATOR_KEY`, not the internal API key other services
//! share) at the `--env` environment's `AgentHarnessServiceUrl`. In a
//! GitHub Actions run, the run's id
//! (`GITHUB_RUN_ID`) names the actor in the harness's audit log.

use std::time::Duration;

use macro_env_var::{env_vars, maybe_env_vars};
use reqwest::header::{HeaderMap, HeaderValue};
use service_urls::AgentHarnessServiceUrl;
use service_urls::macro_env::Environment;
use teammates_control_core::wire::{GITHUB_RUN_HEADER, OPERATOR_KEY_HEADER};
use teammates_control_core::{AdminCommand, AdminError, AdminOutcome};

use crate::cli::Failure;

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
    pub fn new(timeout: Duration, env: Environment) -> Result<Self, rootcause::Report> {
        let key = TeammatesOperatorKey::new()?;
        let mut key = HeaderValue::from_str(key.as_ref())
            .map_err(|_| rootcause::report!("TEAMMATES_OPERATOR_KEY is not a header value"))?;
        key.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(OPERATOR_KEY_HEADER, key);
        if let Some(run) = GithubRunId::new() {
            let run = HeaderValue::from_str(run.as_ref())
                .map_err(|_| rootcause::report!("GITHUB_RUN_ID is not a header value"))?;
            headers.insert(GITHUB_RUN_HEADER, run);
        }
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(timeout)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            url: format!(
                "{}/internal/admin",
                AgentHarnessServiceUrl::default_for_environment(env)
                    .to_string()
                    .trim_end_matches('/')
            ),
            headers,
        })
    }

    /// Run one command. A refused command fails with its [`AdminError`]'s
    /// exit.
    pub async fn run(&self, command: &AdminCommand) -> Result<AdminOutcome, Failure> {
        let mut headers = self.headers.clone();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(&self.url)
            .headers(headers)
            .json(command)
            .send()
            .await
            .map_err(Failure::failed)?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(Failure::failed);
        }
        let body = response.bytes().await.unwrap_or_default();
        Err(match serde_json::from_slice::<AdminError>(&body) {
            Ok(error) => Failure::admin(&error),
            Err(_) => Failure::failed(format!("the harness answered {status}")),
        })
    }
}
