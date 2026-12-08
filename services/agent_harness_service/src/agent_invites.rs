//! The operator path of an agent teammate's creation: the owner's own
//! invite, `POST /team_agents` on authentication_service, the route Members
//! uses, sent with authentication_service's internal key acting as the
//! owner. The route resolves the owner's team and role and runs the same
//! invite; nothing here decides either.

use std::sync::Arc;
use std::time::Duration;

use entity_access_core::ports::EntityAccessService;
use macro_authorization_inbound::INTERNAL_API_KEY_HEADER;
use macro_authorization_inbound::INTERNAL_MACRO_USER_ID_HEADER;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;
use reqwest::header::HeaderValue;
use secretsmanager_client::LocalOrRemoteSecret;
use team_agents_core::agent_admin::{AgentInviteError, AgentInvites, OwnerTeam};
use team_agents_core::models::{CreateTeamAgent, TeamAgent, TeamAgentError};

use crate::config::AuthenticationServiceSecretKey;

#[cfg(test)]
mod test;

/// An invite creates an account, a repository and a mailbox, and buys a
/// computer.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// Sends an owner's invite to authentication_service, and reads their team
/// the way that route's team extractor does. The owner's user id rides in
/// a header and is never logged.
pub(crate) struct AuthAgentInvites<Access> {
    http: reqwest::Client,
    base: service_urls::AuthServiceUrl,
    key: HeaderValue,
    access: Arc<Access>,
}

impl<Access> AuthAgentInvites<Access> {
    /// `key` is authentication_service's own internal key, which its
    /// authorization accepts as an internal caller acting for a user.
    pub(crate) fn new(
        key: &LocalOrRemoteSecret<AuthenticationServiceSecretKey>,
        access: Arc<Access>,
    ) -> anyhow::Result<Self> {
        let key: &str = key.as_ref();
        anyhow::ensure!(
            !key.is_empty(),
            "agent invites need the authentication service's internal key"
        );
        let mut key = HeaderValue::from_str(key)?;
        key.set_sensitive(true);
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .build()?,
            base: service_urls::AuthServiceUrl::new()?,
            key,
            access,
        })
    }
}

/// The message of an error body: `TeamAgentErrorBody` or an extractor's.
#[derive(serde::Deserialize)]
struct ErrorBody {
    message: Option<String>,
}

impl<Access: EntityAccessService> AgentInvites for AuthAgentInvites<Access> {
    #[tracing::instrument(name = "team_agents.operator_owner_team", skip_all, err)]
    async fn owner_team(
        &self,
        owner: &MacroUserIdStr<'_>,
    ) -> Result<Option<OwnerTeam>, TeamAgentError> {
        let found = self
            .access
            .get_user_team(owner)
            .await
            .map_err(TeamAgentError::internal)?;
        Ok(found.map(|found| OwnerTeam {
            team_id: found.team_id,
            role: found.role,
        }))
    }

    #[tracing::instrument(
        name = "team_agents.operator_invite",
        skip_all,
        fields(http.response.status_code = tracing::field::Empty),
        err
    )]
    async fn invite(
        &self,
        owner: &MacroUserIdStr<'_>,
        request: CreateTeamAgent,
    ) -> Result<TeamAgent, AgentInviteError> {
        let mut url = reqwest::Url::parse(&self.base)
            .map_err(|_| AgentInviteError::Upstream("auth service URL".to_owned()))?;
        url.path_segments_mut()
            .map_err(|()| AgentInviteError::Upstream("auth service URL".to_owned()))?
            .pop_if_empty()
            .push("team_agents");
        let owner = HeaderValue::from_str(owner.as_ref())
            .map_err(|_| AgentInviteError::Invalid("the owner's user id".to_owned()))?;
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .http
            .post(url)
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.key.clone())
            .header(INTERNAL_MACRO_USER_ID_HEADER, owner)
            .json(&request)
            .send()
            .await
            .map_err(|_| AgentInviteError::Upstream("auth service unreachable".to_owned()))?;
        let status = response.status();
        tracing::Span::current().record("http.response.status_code", status.as_u16());
        let body = response
            .bytes()
            .await
            .map_err(|_| AgentInviteError::Upstream(format!("auth service answered {status}")))?;
        if status.is_success() {
            return serde_json::from_slice(&body).map_err(|_| {
                AgentInviteError::Upstream("auth service answered no agent".to_owned())
            });
        }
        Err(refusal(status, &body))
    }
}

/// The invite route's refusal, by kind, with its message.
fn refusal(status: StatusCode, body: &[u8]) -> AgentInviteError {
    let message = serde_json::from_slice::<ErrorBody>(body)
        .ok()
        .and_then(|body| body.message)
        .unwrap_or_else(|| status.to_string());
    match status {
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
            AgentInviteError::Invalid(message)
        }
        StatusCode::FORBIDDEN => AgentInviteError::Refused(message),
        // The route's team extractor answers 401 for an owner who is no
        // longer a team admin; a refused internal key does too.
        StatusCode::UNAUTHORIZED => AgentInviteError::Refused(format!(
            "the owner is not an admin of a team, or authentication_service refused the harness's key: {message}"
        )),
        StatusCode::CONFLICT => AgentInviteError::Conflict(message),
        status => AgentInviteError::Upstream(format!("auth service answered {status}: {message}")),
    }
}
