//! Agent teammates' connected apps, removed and revoked through the
//! connectors' internal route on document cognition when an agent is
//! removed.

use std::time::Duration;

use document_cognition_service_url::DocumentCognitionServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use {team_agents_core::models::TeamAgentError, team_agents_core::ports::AgentConnections};

use crate::outbound::internal_cleanup::InternalCleanup;

#[cfg(test)]
mod test;

/// How long one removal may take: each connection is revoked with its
/// provider before the route answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// Removes an agent's connections through document cognition.
#[derive(Clone)]
pub struct CognitionAgentConnections(InternalCleanup);

impl CognitionAgentConnections {
    /// A client for document cognition at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(
        base_url: &DocumentCognitionServiceUrl,
        internal_key: String,
    ) -> Result<Self, Report> {
        InternalCleanup::new(
            "document cognition",
            base_url.as_str(),
            "connectors",
            internal_key,
            REQUEST_TIMEOUT,
        )
        .map(Self)
    }

    /// Remove and revoke every connection the agent holds. Safe to repeat;
    /// an agent holding none is success.
    #[tracing::instrument(name = "agent_connections.revoke_request", skip_all, err)]
    pub async fn revoke_all(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.0.delete(agent).await
    }
}

impl AgentConnections for CognitionAgentConnections {
    async fn revoke_all(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        CognitionAgentConnections::revoke_all(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
