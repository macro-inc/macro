//! The agent part of an agent teammate computer's enrollment, issued by
//! authentication_service, which owns the agent's account and credentials.

use std::time::Duration;

use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use reqwest::{StatusCode, header::HeaderValue};
use {
    hosted_runtimes_core::agent::AgentEnrollment,
    hosted_runtimes_core::agent::AgentEnrollmentError,
    hosted_runtimes_core::agent::AgentEnrollmentFuture,
    hosted_runtimes_core::agent::AgentEnrollmentSource,
    hosted_runtimes_core::enrollment::EnrollmentGeneration, hosted_runtimes_core::ids::ComputerId,
};

#[cfg(test)]
mod test;

/// Calls `POST /internal/team_agent_enrollment/{computer}/{generation}`, and
/// `.../redeliver` for a running guest. Neither response bodies nor
/// credentials are logged.
pub(crate) struct AuthAgentEnrollment {
    http: reqwest::Client,
    base: service_urls::AuthServiceUrl,
    key: HeaderValue,
}

impl AuthAgentEnrollment {
    pub(crate) fn new(internal_api_key: &str) -> anyhow::Result<Self> {
        anyhow::ensure!(
            !internal_api_key.is_empty(),
            "agent enrollment needs the internal API key"
        );
        let mut key = HeaderValue::from_str(internal_api_key)?;
        key.set_sensitive(true);
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(60))
                .build()?,
            base: service_urls::AuthServiceUrl::new()?,
            key,
        })
    }

    /// `route` is the enrollment route's last segment, if any: empty for a
    /// new guest's, `/redeliver` for the running guest's.
    async fn fetch(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
        route: &str,
    ) -> Result<Option<AgentEnrollment>, AgentEnrollmentError> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .http
            .post(format!(
                "{}/internal/team_agent_enrollment/{computer}/{}{route}",
                self.base.trim_end_matches('/'),
                generation.get()
            ))
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.key.clone())
            .send()
            .await
            .map_err(|_| AgentEnrollmentError::IssuanceFailed)?;
        match response.status() {
            StatusCode::NO_CONTENT => Ok(None),
            StatusCode::NOT_FOUND => Err(AgentEnrollmentError::NotFound),
            status if status.is_success() => response
                .json()
                .await
                .map(Some)
                .map_err(|_| AgentEnrollmentError::IssuanceFailed),
            _ => Err(AgentEnrollmentError::IssuanceFailed),
        }
    }
}

impl AgentEnrollmentSource for AuthAgentEnrollment {
    fn issue(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_> {
        let span = tracing::info_span!(
            "computers.agent_enrollment.issue",
            %computer,
            generation = generation.get()
        );
        Box::pin(tracing::Instrument::instrument(
            self.fetch(computer, generation, ""),
            span,
        ))
    }

    fn redeliver(
        &self,
        computer: ComputerId,
        generation: EnrollmentGeneration,
    ) -> AgentEnrollmentFuture<'_> {
        let span = tracing::info_span!(
            "computers.agent_enrollment.redeliver",
            %computer,
            generation = generation.get()
        );
        Box::pin(tracing::Instrument::instrument(
            self.fetch(computer, generation, "/redeliver"),
            span,
        ))
    }
}
