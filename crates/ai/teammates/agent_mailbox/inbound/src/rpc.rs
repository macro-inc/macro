//! The internal gRPC API's agent mailbox half: `email_service_rpc`'s
//! [`AgentMailboxes`] over the agent mailbox use cases, and its [`MailAdmin`]
//! over the `mail` admin commands. The same use cases as the internal HTTP
//! routes, with the same refusals, in the RPC's own types.

#[cfg(test)]
mod test;

use std::sync::Arc;

use agent_mailbox_core::admin::{
    AgentMailboxRecords, MailAdminRefusal, MailboxAdmin, MailboxOwnership, NewestMail,
};
use agent_mailbox_core::models::{
    AgentMailboxError, InjectionRisk, MailMessage, MailboxSetup, MessageDirection, MessagePage,
    ProviderMessageId, ProvisionFailure, SendState,
};
use agent_mailbox_core::ports::{MailProvider, MailboxInventory};
use agent_mailbox_core::service::AgentMailboxUseCases;
use agent_mailbox_core::wire::{AgentMailboxErrorCode, ExistingAgentMailboxResponse};
use email_service_rpc::api as rpc;
use email_service_rpc::{AgentMailboxes, ErrorCode, ErrorResponse, MailAdmin};
use macro_user_id::user_id::MacroUserIdStr;

/// [`AgentMailboxes`] over the agent mailbox use cases.
pub struct AgentMailboxRpc<Service> {
    /// The use cases.
    pub service: Arc<Service>,
}

/// [`MailAdmin`] over the `mail` admin commands.
pub struct MailAdminRpc<Records, Provider> {
    /// The commands.
    pub admin: Arc<MailboxAdmin<Records, Provider>>,
}

/// A mailbox error as the RPC answers it, with the code the HTTP routes
/// answer. Provider and Macro failures are logged here and answered without
/// their detail.
pub(crate) fn mailbox_error(error: AgentMailboxError) -> ErrorResponse {
    let code = match AgentMailboxErrorCode::of(&error) {
        AgentMailboxErrorCode::NotFound => ErrorCode::NotFound,
        AgentMailboxErrorCode::NotAnAgent | AgentMailboxErrorCode::NotInChannel => {
            ErrorCode::Forbidden
        }
        AgentMailboxErrorCode::SendQueueFull | AgentMailboxErrorCode::TooManyExpectations => {
            ErrorCode::LimitReached
        }
        AgentMailboxErrorCode::SendInProgress => ErrorCode::Refused,
        AgentMailboxErrorCode::Invalid => ErrorCode::InvalidRequest,
        AgentMailboxErrorCode::ProviderRejected => ErrorCode::Upstream,
        AgentMailboxErrorCode::ProviderUnavailable => ErrorCode::Unavailable,
        AgentMailboxErrorCode::Internal => ErrorCode::Internal,
    };
    let message = match &error {
        AgentMailboxError::Internal(report) => {
            tracing::error!(error = ?report, "agent mailbox request failed");
            "internal error".to_owned()
        }
        AgentMailboxError::KeyRefused => {
            tracing::error!("the mail provider refused Macro's key");
            "internal error".to_owned()
        }
        other => other.to_string(),
    };
    ErrorResponse::new(code, message)
}

fn message_id(value: &str) -> Result<ProviderMessageId, ErrorResponse> {
    ProviderMessageId::parse(value)
        .map_err(|error| ErrorResponse::new(ErrorCode::InvalidRequest, error.to_string()))
}

fn setup(setup: MailboxSetup) -> rpc::MailboxSetup {
    match setup {
        MailboxSetup::Ready { address } => rpc::MailboxSetup::Ready { address },
        MailboxSetup::Pending => rpc::MailboxSetup::Pending,
        MailboxSetup::Failed {
            reason,
            attempts,
            retry_at,
        } => rpc::MailboxSetup::Failed {
            reason: match reason {
                ProvisionFailure::MailboxLimit => rpc::ProvisionFailure::MailboxLimit,
                ProvisionFailure::ProviderUnavailable => rpc::ProvisionFailure::ProviderUnavailable,
                ProvisionFailure::Rejected => rpc::ProvisionFailure::Rejected,
                ProvisionFailure::KeyRefused => rpc::ProvisionFailure::KeyRefused,
                ProvisionFailure::TeammatesOff => rpc::ProvisionFailure::TeammatesOff,
                ProvisionFailure::Internal => rpc::ProvisionFailure::Internal,
            },
            attempts,
            retry_at,
        },
    }
}

fn direction(direction: MessageDirection) -> rpc::MessageDirection {
    match direction {
        MessageDirection::Inbound => rpc::MessageDirection::Inbound,
        MessageDirection::Outbound => rpc::MessageDirection::Outbound,
    }
}

fn injection_risk(risk: InjectionRisk) -> rpc::InjectionRisk {
    match risk {
        InjectionRisk::None => rpc::InjectionRisk::None,
        InjectionRisk::Low => rpc::InjectionRisk::Low,
        InjectionRisk::Medium => rpc::InjectionRisk::Medium,
        InjectionRisk::High => rpc::InjectionRisk::High,
    }
}

fn send_state(state: SendState) -> rpc::SendState {
    match state {
        SendState::Queued => rpc::SendState::Queued,
        SendState::Sending => rpc::SendState::Sending,
        SendState::Sent => rpc::SendState::Sent,
        SendState::Failed => rpc::SendState::Failed,
    }
}

/// A message as the HTTP routes answer it: no HTML, headers or mailbox.
fn message(message: MailMessage) -> rpc::MailMessage {
    rpc::MailMessage {
        id: message.id.0,
        thread_id: message.thread_id,
        direction: direction(message.direction),
        from: message.from,
        to: message.to,
        cc: message.cc,
        subject: message.subject,
        text_body: message.text_body,
        created_at: message.created_at,
        injection_risk: injection_risk(message.injection_risk),
    }
}

fn indexed(message: agent_mailbox_core::models::IndexedMessage) -> rpc::IndexedMessage {
    rpc::IndexedMessage {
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
        injection_risk: injection_risk(message.injection_risk),
        send_state: message.send_state.map(send_state),
        send_at: message.send_at,
    }
}

impl<Service: AgentMailboxUseCases> AgentMailboxes for AgentMailboxRpc<Service> {
    type Error = ErrorResponse;

    #[tracing::instrument(name = "agent_mailbox.rpc.mailbox", skip_all)]
    async fn mailbox(
        &self,
        agent: MacroUserIdStr<'static>,
    ) -> Result<rpc::ExistingMailbox, ErrorResponse> {
        let address = self
            .service
            .existing_address(&agent)
            .await
            .map_err(mailbox_error)?;
        let mailbox_setup = self.service.setup(&agent).await.map_err(mailbox_error)?;
        let existing = ExistingAgentMailboxResponse::new(address, mailbox_setup);
        Ok(rpc::ExistingMailbox {
            address: existing.address,
            notice: existing.notice,
            setup: setup(existing.setup),
        })
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.messages", skip_all)]
    async fn messages(
        &self,
        agent: MacroUserIdStr<'static>,
        page: rpc::MessagePage,
    ) -> Result<rpc::MessageList, ErrorResponse> {
        let page = MessagePage {
            cursor: page.cursor,
            limit: page.limit,
        };
        let list = self
            .service
            .existing_messages(&agent, page)
            .await
            .map_err(mailbox_error)?;
        Ok(rpc::MessageList {
            messages: list.messages.into_iter().map(message).collect(),
            next_cursor: list.next_cursor,
        })
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.message", skip_all)]
    async fn message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<rpc::OverseenMessage, ErrorResponse> {
        let message_id = self::message_id(&message_id)?;
        let overseen = self
            .service
            .existing_message(&agent, &message_id)
            .await
            .map_err(mailbox_error)?;
        Ok(rpc::OverseenMessage {
            message: message(overseen.message),
            html_body: overseen.html_body,
            replyless_html_body: overseen.replyless_html_body,
        })
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.index", skip_all)]
    async fn indexed_messages(
        &self,
        agent: MacroUserIdStr<'static>,
        after: Option<rpc::IndexCursor>,
    ) -> Result<rpc::IndexPage, ErrorResponse> {
        let after = after
            .map(|after| {
                Ok::<_, ErrorResponse>(agent_mailbox_core::models::IndexCursor {
                    at: after.at,
                    message_id: message_id(&after.message_id)?,
                })
            })
            .transpose()?;
        let page = self
            .service
            .indexed_messages(&agent, after.as_ref())
            .await
            .map_err(mailbox_error)?;
        Ok(rpc::IndexPage {
            messages: page.messages.into_iter().map(indexed).collect(),
            next: page.next.map(|next| rpc::IndexCursor {
                at: next.at,
                message_id: next.message_id.0,
            }),
        })
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.index_entry", skip_all)]
    async fn indexed_message(
        &self,
        agent: MacroUserIdStr<'static>,
        message_id: String,
    ) -> Result<rpc::IndexedMessage, ErrorResponse> {
        let message_id = self::message_id(&message_id)?;
        let message = self
            .service
            .indexed_message(&agent, &message_id)
            .await
            .map_err(mailbox_error)?;
        Ok(indexed(message))
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.provision", skip_all)]
    async fn provision(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.service
            .provision(&agent)
            .await
            .map_err(mailbox_error)?;
        Ok(())
    }

    #[tracing::instrument(name = "agent_mailbox.rpc.release", skip_all)]
    async fn release(&self, agent: MacroUserIdStr<'static>) -> Result<(), ErrorResponse> {
        self.service.release(&agent).await.map_err(mailbox_error)
    }
}

fn command(command: rpc::MailCommand) -> agent_mailbox_core::admin::MailCommand {
    use agent_mailbox_core::admin::MailCommand;
    match command {
        rpc::MailCommand::List => MailCommand::List {},
        rpc::MailCommand::Release { agent, confirm } => MailCommand::Release { agent, confirm },
        rpc::MailCommand::DeleteOrphan { mailbox, confirm } => {
            MailCommand::DeleteOrphan { mailbox, confirm }
        }
    }
}

fn outcome(outcome: agent_mailbox_core::admin::MailOutcome) -> rpc::MailOutcome {
    use agent_mailbox_core::admin::MailOutcome;
    match outcome {
        MailOutcome::Mailboxes {
            environment,
            mailboxes,
        } => rpc::MailOutcome::Mailboxes {
            environment,
            mailboxes: mailboxes
                .into_iter()
                .map(|view| rpc::MailboxView {
                    id: view.id,
                    ownership: match view.ownership {
                        MailboxOwnership::ThisEnvironment { agent } => {
                            rpc::MailboxOwnership::ThisEnvironment { agent }
                        }
                        MailboxOwnership::OtherEnvironment { environment } => {
                            rpc::MailboxOwnership::OtherEnvironment { environment }
                        }
                        MailboxOwnership::Orphan => rpc::MailboxOwnership::Orphan,
                        MailboxOwnership::Recording => rpc::MailboxOwnership::Recording,
                        MailboxOwnership::Untagged => rpc::MailboxOwnership::Untagged,
                    },
                    created_at: view.created_at,
                    message_count: view.message_count,
                    newest_mail: match view.newest_mail {
                        NewestMail::None => rpc::NewestMail::None,
                        NewestMail::At { at } => rpc::NewestMail::At(at),
                        NewestMail::Unknown => rpc::NewestMail::Unknown,
                    },
                })
                .collect(),
        },
        MailOutcome::NothingToRelease => rpc::MailOutcome::NothingToRelease,
        MailOutcome::Released { mailbox } => rpc::MailOutcome::Released { mailbox },
        MailOutcome::Deleted { mailbox } => rpc::MailOutcome::Deleted { mailbox },
    }
}

/// A refusal as the RPC answers it: the operator's message travels as is.
fn admin_error(refusal: MailAdminRefusal) -> ErrorResponse {
    let message = refusal.to_string();
    let code = match refusal {
        MailAdminRefusal::Invalid { .. } => ErrorCode::InvalidRequest,
        MailAdminRefusal::NotFound { .. } => ErrorCode::NotFound,
        MailAdminRefusal::Refused { .. } => ErrorCode::Refused,
        MailAdminRefusal::Upstream { .. } => ErrorCode::Upstream,
        MailAdminRefusal::Internal => ErrorCode::Internal,
    };
    ErrorResponse::new(code, message)
}

impl<Records, Provider> MailAdmin for MailAdminRpc<Records, Provider>
where
    Records: AgentMailboxRecords,
    Provider: MailProvider + MailboxInventory,
{
    type Error = ErrorResponse;

    async fn run(&self, command: rpc::MailCommand) -> Result<rpc::MailOutcome, ErrorResponse> {
        self.admin
            .run(self::command(command))
            .await
            .map(outcome)
            .map_err(|error| admin_error(crate::admin_router::refusal(error)))
    }
}
