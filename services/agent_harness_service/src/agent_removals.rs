//! The operator path of an agent teammate's removal, run by
//! authentication_service, which owns agents' accounts:
//! `DELETE /internal/team_agent_removal/{team}/{agent}`.

use std::time::Duration;

use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;
use reqwest::header::HeaderValue;
use secretsmanager_client::LocalOrRemoteSecret;
use team_agents::domain::agent_admin::AgentRemovals;
use team_agents::domain::models::TeamAgentError;
use uuid::Uuid;

use crate::config::AuthenticationServiceSecretKey;

#[cfg(test)]
mod test;

/// A removal releases a computer, keys, connections, a mailbox and a
/// repository in turn.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Calls authentication_service's internal removal route. The agent's user
/// id is in the path, never logged.
pub(crate) struct AuthAgentRemovals {
    http: reqwest::Client,
    base: macro_service_urls::AuthServiceUrl,
    key: HeaderValue,
}

impl AuthAgentRemovals {
    /// `key` is authentication_service's own internal key: its internal
    /// routes refuse the shared `INTERNAL_API_KEY`.
    pub(crate) fn new(
        key: &LocalOrRemoteSecret<AuthenticationServiceSecretKey>,
    ) -> anyhow::Result<Self> {
        let key: &str = key.as_ref();
        anyhow::ensure!(
            !key.is_empty(),
            "agent removal needs the authentication service's internal key"
        );
        let mut key = HeaderValue::from_str(key)?;
        key.set_sensitive(true);
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .build()?,
            base: macro_service_urls::AuthServiceUrl::new()?,
            key,
        })
    }
}

impl AgentRemovals for AuthAgentRemovals {
    #[tracing::instrument(name = "team_agents.operator_removal", skip_all, fields(%team_id), err)]
    async fn finish_removal(
        &self,
        team_id: Uuid,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<(), TeamAgentError> {
        let mut url = reqwest::Url::parse(&self.base)
            .map_err(|_| TeamAgentError::Internal(rootcause::report!("auth service URL")))?;
        url.path_segments_mut()
            .map_err(|()| TeamAgentError::Internal(rootcause::report!("auth service URL")))?
            .pop_if_empty()
            .extend([
                "internal",
                "team_agent_removal",
                &team_id.to_string(),
                agent.as_ref(),
            ]);
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .http
            .delete(url)
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.key.clone())
            .send()
            .await
            .map_err(|_| {
                TeamAgentError::Internal(rootcause::report!("auth service unreachable"))
            })?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::NOT_FOUND => Err(TeamAgentError::NotFound),
            status => Err(TeamAgentError::Internal(rootcause::report!(
                "auth service answered {status}"
            ))),
        }
    }
}
