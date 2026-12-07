//! An agent's mailbox, read only, through email_service's internal gRPC API:
//! what the agent's team admins see of it. Never makes a mailbox.

use email_service_rpc::api::{
    IndexCursor, IndexedMessage, InjectionRisk as RpcInjectionRisk, MailMessage, MailboxSetup,
    MessageDirection, MessagePage, OverseenMessage, ProvisionFailure, SendState,
};
use email_service_rpc::client::EmailRpcClient;
use email_service_rpc::{AgentMailboxes, CallError, ErrorCode};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;

use team_agents_core::{
    models::TeamAgentError,
    oversight::{
        AgentMailboxReader, InjectionRisk, MailList, MailPageRequest, TeamAgentMail,
        TeamAgentMailCursor, TeamAgentMailDirection, TeamAgentMailEntry, TeamAgentMailIndexPage,
        TeamAgentMailSendState, TeamAgentMailbox, TeamAgentMailboxFailure, TeamAgentMailboxSetup,
    },
};

#[cfg(test)]
mod test;

/// Reads agent mailboxes through email_service's [`AgentMailboxes`].
#[derive(Clone)]
pub struct EmailServiceMailReader<Mailboxes = EmailRpcClient> {
    mailboxes: Mailboxes,
}

impl<Mailboxes: AgentMailboxes> EmailServiceMailReader<Mailboxes> {
    /// A reader over `mailboxes`, the process's email service client.
    pub fn new(mailboxes: Mailboxes) -> Self {
        Self { mailboxes }
    }
}

/// A failed read the reader has no answer of its own for: a refusal it does
/// not expect, or email_service unreachable or failing.
fn unavailable(error: impl CallError) -> TeamAgentError {
    TeamAgentError::MailUnavailable(rootcause::Report::new(error).into_dynamic())
}

fn setup(setup: MailboxSetup) -> TeamAgentMailboxSetup {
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
fn listed_mail(message: MailMessage) -> TeamAgentMail {
    mail(OverseenMessage {
        message,
        html_body: None,
        replyless_html_body: None,
    })
}

fn mail(overseen: OverseenMessage) -> TeamAgentMail {
    let OverseenMessage {
        message,
        html_body,
        replyless_html_body,
    } = overseen;
    TeamAgentMail {
        id: message.id,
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

impl<Mailboxes: AgentMailboxes> AgentMailboxReader for EmailServiceMailReader<Mailboxes> {
    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "mailbox"),
        err
    )]
    async fn mailbox(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<TeamAgentMailbox, TeamAgentError> {
        // A null address is the agent having no mailbox yet; reading never
        // makes one.
        let mailbox = self
            .mailboxes
            .mailbox(agent.clone().into_owned())
            .await
            .map_err(unavailable)?;
        Ok(TeamAgentMailbox {
            address: mailbox.address,
            notice: mailbox.notice,
            setup: setup(mailbox.setup),
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "messages"),
        err
    )]
    async fn messages(
        &self,
        agent: &MacroUserIdStr<'_>,
        page: &MailPageRequest,
    ) -> Result<MailList, TeamAgentError> {
        let page = MessagePage {
            cursor: page.cursor.clone(),
            limit: page.limit,
        };
        let list = self
            .mailboxes
            .messages(agent.clone().into_owned(), page)
            .await
            .map_err(|error| match error.code() {
                // The host refuses a bad limit or cursor as invalid.
                Some(ErrorCode::InvalidRequest) => TeamAgentError::InvalidMailPage,
                _ => unavailable(error),
            })?;
        Ok(MailList {
            messages: list.messages.into_iter().map(listed_mail).collect(),
            next_cursor: list.next_cursor,
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "message"),
        err
    )]
    async fn message(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMail>, TeamAgentError> {
        match self
            .mailboxes
            .message(agent.clone().into_owned(), message_id.to_owned())
            .await
        {
            Ok(message) => Ok(Some(mail(message))),
            Err(error) => absent(error),
        }
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "index"),
        err
    )]
    async fn index(
        &self,
        agent: &MacroUserIdStr<'_>,
        after: Option<&TeamAgentMailCursor>,
    ) -> Result<TeamAgentMailIndexPage, TeamAgentError> {
        let after = after.map(|after| IndexCursor {
            at: after.at,
            message_id: after.message_id.clone(),
        });
        let page = self
            .mailboxes
            .indexed_messages(agent.clone().into_owned(), after)
            .await
            .map_err(|error| match error.code() {
                Some(ErrorCode::InvalidRequest) => TeamAgentError::InvalidMailPage,
                _ => unavailable(error),
            })?;
        Ok(TeamAgentMailIndexPage {
            messages: page.messages.into_iter().map(entry).collect(),
            next: page.next.map(|next| TeamAgentMailCursor {
                at: next.at,
                message_id: next.message_id,
            }),
        })
    }

    #[tracing::instrument(
        name = "agent_mailbox.read_request",
        skip_all,
        fields(operation = "index_entry"),
        err
    )]
    async fn index_entry(
        &self,
        agent: &MacroUserIdStr<'_>,
        message_id: &str,
    ) -> Result<Option<TeamAgentMailEntry>, TeamAgentError> {
        match self
            .mailboxes
            .indexed_message(agent.clone().into_owned(), message_id.to_owned())
            .await
        {
            Ok(message) => Ok(Some(entry(message))),
            Err(error) => absent(error),
        }
    }
}

/// A one-message read that failed. Not found: not in the agent's mailbox,
/// or it has none. Invalid: not an id the provider would issue, so in no
/// mailbox either. Anything else, a transport failure included, is an
/// outage, never "no such message".
fn absent<Found>(error: impl CallError) -> Result<Option<Found>, TeamAgentError> {
    match error.code() {
        Some(ErrorCode::NotFound | ErrorCode::InvalidRequest) => Ok(None),
        _ => Err(unavailable(error)),
    }
}

fn direction(direction: MessageDirection) -> TeamAgentMailDirection {
    match direction {
        MessageDirection::Inbound => TeamAgentMailDirection::Inbound,
        MessageDirection::Outbound => TeamAgentMailDirection::Outbound,
    }
}

fn injection_risk(risk: RpcInjectionRisk) -> InjectionRisk {
    match risk {
        RpcInjectionRisk::None => InjectionRisk::None,
        RpcInjectionRisk::Low => InjectionRisk::Low,
        RpcInjectionRisk::Medium => InjectionRisk::Medium,
        RpcInjectionRisk::High => InjectionRisk::High,
    }
}

fn entry(message: IndexedMessage) -> TeamAgentMailEntry {
    TeamAgentMailEntry {
        message_id: message.message_id,
        thread_id: message.thread_id,
        direction: direction(message.direction),
        from: message.from,
        to: message.to,
        cc: message.cc,
        subject: message.subject,
        preview: message.preview,
        text_body: message.text_body,
        at: message.at,
        injection_risk: injection_risk(message.injection_risk),
        send_state: message.send_state.map(|state| match state {
            SendState::Queued => TeamAgentMailSendState::Queued,
            SendState::Sending => TeamAgentMailSendState::Sending,
            SendState::Sent => TeamAgentMailSendState::Sent,
            SendState::Failed => TeamAgentMailSendState::Failed,
        }),
        send_at: message.send_at,
    }
}
