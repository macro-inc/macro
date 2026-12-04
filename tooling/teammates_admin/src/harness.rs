//! agent_harness_service's internal routes, as this environment's internal
//! caller: `INTERNAL_API_KEY` at `AgentHarnessServiceUrl`. Areas whose
//! service holds the database, AWS grants or keys (`proxies`, `computers`,
//! `channels`, `runtime`) go through here, so the operator holds only that key.
//! [`Harness::admin`] is the control plane's one endpoint, `POST /internal/admin`.

use std::time::Duration;

use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use macro_env_var::env_vars;
use reqwest::Method;
use reqwest::header::{HeaderMap, HeaderValue};
use serde::Serialize;
use serde::de::DeserializeOwned;
use service_urls::AgentHarnessServiceUrl;
use teammates_control_core::AdminCommand;
use teammates_control_core::AdminError;
use teammates_control_core::AdminOutcome;

env_vars! {
    struct InternalApiKey;
}

/// The harness's internal routes.
pub struct Harness {
    client: reqwest::Client,
    base: String,
    key: HeaderValue,
}

impl Harness {
    /// A client whose calls each take at most `timeout`.
    pub fn new(timeout: Duration) -> Result<Self, rootcause::Report> {
        let key = InternalApiKey::new()?;
        let mut key = HeaderValue::from_str(key.as_ref())
            .map_err(|_| rootcause::report!("INTERNAL_API_KEY is not a header value"))?;
        key.set_sensitive(true);
        Ok(Self {
            client: reqwest::Client::builder().timeout(timeout).build()?,
            base: AgentHarnessServiceUrl::new()?
                .to_string()
                .trim_end_matches('/')
                .to_owned(),
            key,
        })
    }

    /// `GET path`.
    pub async fn get<Answer: DeserializeOwned>(
        &self,
        path: &str,
    ) -> Result<Answer, rootcause::Report> {
        self.call(Method::GET, path, None::<&()>).await
    }

    /// `POST path`, with `body` as JSON when given.
    pub async fn post<Body: Serialize, Answer: DeserializeOwned>(
        &self,
        path: &str,
        body: Option<&Body>,
    ) -> Result<Answer, rootcause::Report> {
        self.call(Method::POST, path, body).await
    }

    /// `PUT path` with `body` as JSON.
    pub async fn put<Body: Serialize, Answer: DeserializeOwned>(
        &self,
        path: &str,
        body: &Body,
    ) -> Result<Answer, rootcause::Report> {
        self.call(Method::PUT, path, Some(body)).await
    }

    /// Run one control plane command (`POST /internal/admin`). A refused
    /// command is its [`AdminError`].
    pub async fn admin(&self, command: &AdminCommand) -> Result<AdminOutcome, rootcause::Report> {
        let response = self
            .request(Method::POST, "/internal/admin")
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

    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        let mut headers = HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        headers.insert(INTERNAL_API_KEY_HEADER, self.key.clone());
        self.client
            .request(method, format!("{}{path}", self.base))
            .headers(headers)
    }

    async fn call<Body: Serialize, Answer: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&Body>,
    ) -> Result<Answer, rootcause::Report> {
        let request = self.request(method, path);
        let request = match body {
            Some(body) => request.json(body),
            None => request,
        };
        let response = request.send().await?;
        let status = response.status();
        if status.is_success() {
            return Ok(response.json().await?);
        }
        // The routes' messages name ids, versions and line numbers, never
        // what the request carried.
        let message = response.text().await.unwrap_or_default();
        Err(rootcause::report!(
            "the harness answered {status}: {message}"
        ))
    }
}
