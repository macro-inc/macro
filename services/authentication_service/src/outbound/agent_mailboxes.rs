//! Agent teammates' email mailboxes, deleted through email_service's internal
//! route when an agent is removed or its account deleted.

use std::time::Duration;

use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_service_urls::EmailServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};
use team_agents::domain::{models::TeamAgentError, ports::AgentMailboxes};

#[cfg(test)]
mod test;

/// How long one release may take: email_service deletes the provider mailbox
/// before it answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Deletes agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceAgentMailboxes {
    client: reqwest::Client,
    base_url: String,
    internal_key: String,
}

impl EmailServiceAgentMailboxes {
    /// A client for email_service at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(base_url: &EmailServiceUrl, internal_key: String) -> Result<Self, Report> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.as_str().trim_end_matches('/').to_owned(),
            internal_key,
        })
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without one is success.
    #[tracing::instrument(name = "agent_mailbox.release_request", skip_all, err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        let url = format!(
            "{}/internal/agent-mailboxes/user/{}",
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
            .context("email_service unreachable")?;

        let status = response.status();
        if status != reqwest::StatusCode::NO_CONTENT {
            return Err(
                rootcause::report!("email_service did not delete the agent mailbox")
                    .attach(format!("status: {status}")),
            );
        }
        Ok(())
    }
}

impl AgentMailboxes for EmailServiceAgentMailboxes {
    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::release(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
