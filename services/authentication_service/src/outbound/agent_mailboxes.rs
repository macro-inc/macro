//! Agent teammates' email mailboxes through email_service's internal routes:
//! deleted when an agent is removed or its account deleted, and read (never
//! made) for the agent's team admins.

use std::time::Duration;

use agent_mailbox::domain::models::{MessageList, OverseenMailMessage};
use agent_mailbox::wire::{
    AgentMailboxErrorBody, AgentMailboxErrorCode, ExistingAgentMailboxResponse,
};
use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_service_urls::EmailServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};
use team_agents::domain::{
    models::TeamAgentError,
    oversight::{
        AgentMailboxReader, MailList, MailPageRequest, TeamAgentMail, TeamAgentMailDirection,
        TeamAgentMailbox, TeamAgentMailboxFailure, TeamAgentMailboxSetup,
    },
    ports::AgentMailboxes,
};

use crate::outbound::internal_cleanup::InternalCleanup;

#[cfg(test)]
mod test;

/// How long one release may take: email_service deletes the provider mailbox
/// before it answers.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Makes, deletes and reads agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceAgentMailboxes {
    cleanup: InternalCleanup,
    client: reqwest::Client,
    base_url: String,
    internal_key: String,
}

impl EmailServiceAgentMailboxes {
    /// A client for email_service at `base_url`, authenticated with the
    /// fleet-wide internal key.
    pub fn new(base_url: &EmailServiceUrl, internal_key: String) -> Result<Self, Report> {
        Ok(Self {
            cleanup: InternalCleanup::new(
                "email_service",
                base_url.as_str(),
                "agent-mailboxes",
                internal_key.clone(),
                REQUEST_TIMEOUT,
            )?,
            client: reqwest::Client::builder()
                .timeout(REQUEST_TIMEOUT)
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            base_url: base_url.as_str().trim_end_matches('/').to_owned(),
            internal_key,
        })
    }

    /// Make the agent's mailbox now. Safe to repeat.
    #[tracing::instrument(name = "agent_mailbox.provision_request", skip_all, err)]
    pub async fn provision(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.cleanup.put(agent).await
    }

    /// Delete the agent's mailbox and its mail. Safe to repeat; an agent
    /// without one is success.
    #[tracing::instrument(name = "agent_mailbox.release_request", skip_all, err)]
    pub async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), Report> {
        self.cleanup.delete(agent).await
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

    /// The typed refusal of a failed read, or an error when the answer
    /// carries none: a bare `404` from a route that isn't deployed is an
    /// outage, never "no mailbox" or "no such message".
    async fn refusal(response: reqwest::Response) -> Result<AgentMailboxErrorCode, Report> {
        let status = response.status();
        let refused: AgentMailboxErrorBody = response
            .json()
            .await
            .map_err(reqwest::Error::without_url)
            .context("email_service refused an agent mailbox read without a reason")
            .attach(format!("status: {status}"))?;
        Ok(refused.code)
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

fn setup(setup: agent_mailbox::domain::models::MailboxSetup) -> TeamAgentMailboxSetup {
    use agent_mailbox::domain::models::{MailboxSetup, ProvisionFailure};
    match setup {
        MailboxSetup::Ready { .. } => TeamAgentMailboxSetup::Ready,
        MailboxSetup::Pending => TeamAgentMailboxSetup::Pending,
        MailboxSetup::Failed {
            reason,
            attempts,
            retry_at,
        } => TeamAgentMailboxSetup::Failed {
            reason: match reason {
                ProvisionFailure::MailboxLimit => TeamAgentMailboxFailure::MailboxLimit,
                ProvisionFailure::ProviderUnavailable => {
                    TeamAgentMailboxFailure::ProviderUnavailable
                }
                ProvisionFailure::Rejected => TeamAgentMailboxFailure::Rejected,
                ProvisionFailure::KeyRefused => TeamAgentMailboxFailure::KeyRefused,
                ProvisionFailure::TeammatesOff => TeamAgentMailboxFailure::TeammatesOff,
                ProvisionFailure::Internal => TeamAgentMailboxFailure::Internal,
            },
            attempts,
            retry_at,
        },
    }
}

/// A message of a list; listings carry no bodies.
fn listed_mail(message: agent_mailbox::domain::models::MailMessage) -> TeamAgentMail {
    mail(OverseenMailMessage {
        message,
        html_body: None,
        replyless_html_body: None,
    })
}

fn mail(overseen: OverseenMailMessage) -> TeamAgentMail {
    use agent_mailbox::domain::models::MessageDirection;
    let OverseenMailMessage {
        message,
        html_body,
        replyless_html_body,
    } = overseen;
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
        html_body,
        replyless_html_body,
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
        // A null address is the agent having no mailbox yet; reading never
        // makes one.
        let mailbox: ExistingAgentMailboxResponse = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(TeamAgentMailbox {
            address: mailbox.address,
            notice: mailbox.notice,
            setup: setup(mailbox.setup),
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
        if !response.status().is_success() {
            let code = Self::refusal(response)
                .await
                .map_err(TeamAgentError::MailUnavailable)?;
            // The host refuses a bad limit or cursor as `invalid`.
            return Err(match code {
                AgentMailboxErrorCode::Invalid => TeamAgentError::InvalidMailPage,
                other => TeamAgentError::MailUnavailable(rootcause::report!(
                    "email_service refused an agent mailbox read: {other}"
                )),
            });
        }
        let list: MessageList = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(MailList {
            messages: list.messages.into_iter().map(listed_mail).collect(),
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
        if !response.status().is_success() {
            let code = Self::refusal(response)
                .await
                .map_err(TeamAgentError::MailUnavailable)?;
            // `not_found`: not in the agent's mailbox, or it has none.
            // `invalid`: not an id the provider would issue, so in no
            // mailbox either.
            return match code {
                AgentMailboxErrorCode::NotFound | AgentMailboxErrorCode::Invalid => Ok(None),
                other => Err(TeamAgentError::MailUnavailable(rootcause::report!(
                    "email_service refused an agent mailbox read: {other}"
                ))),
            };
        }
        let message: OverseenMailMessage = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(Some(mail(message)))
    }
}

impl AgentMailboxes for EmailServiceAgentMailboxes {
    async fn provision(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::provision(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }

    async fn release(&self, agent: &MacroUserIdStr<'_>) -> Result<(), TeamAgentError> {
        EmailServiceAgentMailboxes::release(self, agent)
            .await
            .map_err(TeamAgentError::Internal)
    }
}
