//! Agent teammates' connected apps, removed and revoked through the
//! connectors' internal route on document cognition when an agent is
//! removed.

use std::time::Duration;

use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_service_urls::DocumentCognitionServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};
use team_agents::domain::{models::TeamAgentError, ports::AgentConnections};

#[cfg(test)]
mod test;

/// How long one removal may take: each connection is revoked with its
/// provider before the route answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Removes an agent's connections through document cognition.
#[derive(Clone)]
pub struct CognitionAgentConnections {
    client: reqwest::Client,
    base_url: String,
    internal_key: String,
}

impl CognitionAgentConnections {
    /// A client for document cognition at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(base_url: &DocumentCognitionServiceUrl, internal_key: String) -> Result<Self, Report> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.as_str().trim_end_matches('/').to_owned(),
            internal_key,
        })
    }

    /// Remove and revoke every connection the agent holds. Safe to repeat;
    /// an agent holding none is success.
    #[tracing::instrument(name = "agent_connections.revoke_request", skip_all, err)]
    pub async fn revoke_all(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        let url = format!(
            "{}/internal/connectors/user/{}",
            self.base_url,
            urlencoding::encode(agent.as_ref())
        );
        let mut trace_headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace_headers);
        let response = self
            .client
            .delete(url)
            .headers(trace_headers)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_key)
            .send()
            .await
            // The URL carries the agent's user id, an email: keep it out of
            // the error, which is logged.
            .map_err(reqwest::Error::without_url)
            .context("document cognition unreachable")?;

        let status = response.status();
        if status != reqwest::StatusCode::NO_CONTENT {
            return Err(
                rootcause::report!("document cognition did not remove the agent's connections")
                    .attach(format!("status: {status}")),
            );
        }
        Ok(())
    }
}

impl AgentConnections for CognitionAgentConnections {
    async fn revoke_all(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        CognitionAgentConnections::revoke_all(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
