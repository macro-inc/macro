//! An agent's mailbox, read only, through email_service's internal routes:
//! what the agent's team admins see of it. Never makes a mailbox.

use std::time::Duration;

use agent_mailbox::domain::models::{
    IndexPage, IndexedMessage, MessageList, OverseenMailMessage, SendState,
};
use agent_mailbox::wire::{
    AgentMailboxErrorBody, AgentMailboxErrorCode, ExistingAgentMailboxResponse,
};
use macro_authorization::INTERNAL_API_KEY_HEADER;
use macro_service_urls::EmailServiceUrl;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};

use crate::domain::{
    models::TeamAgentError,
    oversight::{
        AgentMailboxReader, MailList, MailPageRequest, TeamAgentMail, TeamAgentMailCursor,
        TeamAgentMailDirection, TeamAgentMailEntry, TeamAgentMailIndexPage, TeamAgentMailSendState,
        TeamAgentMailbox, TeamAgentMailboxFailure, TeamAgentMailboxSetup,
    },
};

#[cfg(test)]
mod test;

/// How long one read may take.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// Reads agent mailboxes through email_service.
#[derive(Clone)]
pub struct EmailServiceMailReader {
    client: reqwest::Client,
    base_url: String,
    internal_key: String,
}

impl EmailServiceMailReader {
    /// A reader for email_service at `base_url`, authenticated with the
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
}

impl EmailServiceMailReader {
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
    let OverseenMailMessage {
        message,
        html_body,
        replyless_html_body,
    } = overseen;
    TeamAgentMail {
        id: message.id.0,
        thread_id: message.thread_id,
        direction: direction(message.direction),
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

impl AgentMailboxReader for EmailServiceMailReader {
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
    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "index", http.status = tracing::field::Empty),
        err
    )]
    async fn index(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        let query = match after {
            None => Vec::new(),
            Some(after) => vec![
                ("afterAt", after.at.to_rfc3339()),
                ("afterId", after.message_id.clone()),
            ],
        };
        let response = self
            .read(agent, "/index", &query)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        if !response.status().is_success() {
            let code = Self::refusal(response)
                .await
                .map_err(TeamAgentError::MailUnavailable)?;
            return Err(match code {
                AgentMailboxErrorCode::Invalid => TeamAgentError::InvalidMailPage,
                other => TeamAgentError::MailUnavailable(rootcause::report!(
                    "email_service refused an agent mailbox read: {other}"
                )),
            });
        }
        let page: IndexPage = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(TeamAgentMailIndexPage {
            messages: page.messages.into_iter().map(entry).collect(),
            next: page.next.map(|next| TeamAgentMailCursor {
                at: next.at,
                message_id: next.message_id.0,
            }),
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "index_entry", http.status = tracing::field::Empty),
        err
    )]
    async fn index_entry(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMailEntry>, TeamAgentError> {
        let path = format!("/index/{}", urlencoding::encode(message_id));
        let response = self
            .read(agent, &path, &[])
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        if !response.status().is_success() {
            let code = Self::refusal(response)
                .await
                .map_err(TeamAgentError::MailUnavailable)?;
            return match code {
                AgentMailboxErrorCode::NotFound | AgentMailboxErrorCode::Invalid => Ok(None),
                other => Err(TeamAgentError::MailUnavailable(rootcause::report!(
                    "email_service refused an agent mailbox read: {other}"
                ))),
            };
        }
        let message: IndexedMessage = Self::json(response)
            .await
            .map_err(TeamAgentError::MailUnavailable)?;
        Ok(Some(entry(message)))
    }
}

fn direction(direction: agent_mailbox::domain::models::MessageDirection) -> TeamAgentMailDirection {
    use agent_mailbox::domain::models::MessageDirection;
    match direction {
        MessageDirection::Inbound => TeamAgentMailDirection::Inbound,
        MessageDirection::Outbound => TeamAgentMailDirection::Outbound,
    }
}

fn entry(message: IndexedMessage) -> TeamAgentMailEntry {
    TeamAgentMailEntry {
        message_id: message.message_id.0,
        thread_id: message.thread_id,
        direction: direction(message.direction),
        from: message.from,
        to: message.to,
        cc: message.cc,
        subject: message.subject,
        preview: message.preview,
        text_body: message.text_body,
        at: message.at,
        injection_risk: message.injection_risk,
        send_state: message.send_state.map(|state| match state {
            SendState::Queued => TeamAgentMailSendState::Queued,
            SendState::Sending => TeamAgentMailSendState::Sending,
            SendState::Sent => TeamAgentMailSendState::Sent,
            SendState::Failed => TeamAgentMailSendState::Failed,
        }),
        send_at: message.send_at,
    }
}
