//! Agent teammates' email mailboxes through email_service's internal routes:
//! deleted when an agent is removed or its account deleted, and read (never
//! made) for the agent's team admins.

use std::time::Duration;

use agent_mailbox::domain::models::MessageList;
use agent_mailbox::wire::AgentMailboxResponse;
use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_service_urls::EmailServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};
use team_agents::domain::{
    models::TeamAgentError,
    oversight::{
        AgentMailboxReader, MailList, MailPageRequest, TeamAgentMail, TeamAgentMailDirection,
        TeamAgentMailbox,
    },
    ports::AgentMailboxes,
};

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

impl EmailServiceAgentMailboxes {
    /// GET `path` under the agent's internal mailbox route, with trace
    /// context and the internal key.
    async fn read(
        &self,
        agent: &MacroUserIdStr<'_>,
        path: &str,
        query: &[(&str, String)],
    ) -> Result<reqwest::Response, Report> {
        let url = format!(
            "{}/internal/agent-mailboxes/user/{}{path}",
            self.base_url,
            urlencoding::encode(agent.as_ref())
        );
        let mut trace_headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut trace_headers);
        let response = self
            .client
            .get(url)
            .query(query)
            .headers(trace_headers)
            .header(INTERNAL_API_KEY_HEADER, &self.internal_key)
            .send()
            .await
            // The URL carries the agent's user id, an email: keep it out of
            // the error, which is logged.
            .map_err(reqwest::Error::without_url)
            .context("email_service unreachable")?;
        tracing::Span::current().record("http.status", response.status().as_u16());
        Ok(response)
    }

    /// Read a JSON body, keeping the URL out of the error.
    async fn json<Body: serde::de::DeserializeOwned>(
        response: reqwest::Response,
    ) -> Result<Body, Report> {
        let status = response.status();
        if !status.is_success() {
            return Err(
                rootcause::report!("email_service refused an agent mailbox read")
                    .attach(format!("status: {status}")),
            );
        }
        Ok(response
            .json()
            .await
            .map_err(reqwest::Error::without_url)
            .context("email_service answered an unreadable agent mailbox body")?)
    }
}

fn mail(message: agent_mailbox::domain::models::MailMessage) -> TeamAgentMail {
    use agent_mailbox::domain::models::MessageDirection;
    TeamAgentMail {
        id: message.id.0,
        thread_id: message.thread_id,
        direction: match message.direction {
            MessageDirection::Inbound => TeamAgentMailDirection::Inbound,
            MessageDirection::Outbound => TeamAgentMailDirection::Outbound,
        },
        from: message.from,
        to: message.to,
        cc: message.cc,
        subject: message.subject,
        text_body: message.text_body,
        created_at: message.created_at,
    }
}

impl AgentMailboxReader for EmailServiceAgentMailboxes {
    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "mailbox", http.status = tracing::field::Empty),
        err
    )]
    async fn mailbox(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        let response = self
            .read(agent, "", &[])
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        // 404: the agent hasn't used email yet, and reading never makes a
        // mailbox.
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(TeamAgentMailbox {
                address: None,
                notice: None,
            });
        }
        let mailbox: AgentMailboxResponse = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(TeamAgentMailbox {
            address: Some(mailbox.address),
            notice: mailbox.notice,
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "messages", http.status = tracing::field::Empty),
        err
    )]
    async fn messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: &MailPageRequest,
    ) -> Result<MailList, TeamAgentError> {
        let mut query = Vec::new();
        if let Some(cursor) = &page.cursor {
            query.push(("cursor", cursor.clone()));
        }
        if let Some(limit) = page.limit {
            query.push(("limit", limit.to_string()));
        }
        let response = self
            .read(agent, "/messages", &query)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        // The host refuses a bad limit or cursor with a 400.
        if response.status() == reqwest::StatusCode::BAD_REQUEST {
            return Err(TeamAgentError::InvalidMailPage);
        }
        let list: MessageList = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(MailList {
            messages: list.messages.into_iter().map(mail).collect(),
            next_cursor: list.next_cursor,
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "message", http.status = tracing::field::Empty),
        err
    )]
    async fn message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMail>, TeamAgentError> {
        let path = format!("/messages/{}", urlencoding::encode(message_id));
        let response = self
            .read(agent, &path, &[])
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        // 404: not in the agent's mailbox, or it has none. 400: not an id
        // the provider would issue, so in no mailbox either.
        if matches!(
            response.status(),
            reqwest::StatusCode::NOT_FOUND | reqwest::StatusCode::BAD_REQUEST
        ) {
            return Ok(None);
        }
        let message = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(Some(mail(message)))
    }
}

impl AgentMailboxes for EmailServiceAgentMailboxes {
    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::release(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
