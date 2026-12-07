//! The `mail` area over email_service's internal gRPC API (`MailAdmin`),
//! which holds the mail provider key and `agent_mailbox`: the harness
//! forwards the command as is, under its mTLS identity and with the trace
//! context.

use email_service_rpc::api;
use email_service_rpc::client::EmailRpcClient;
use email_service_rpc::{CallError, ErrorCode, MailAdmin};

use teammates_control_core::areas::mail::{
    MailCommand, MailOutcome, MailboxOwnership, MailboxView, NewestMail,
};
use teammates_control_core::{AdminError, MailArea};

/// email_service's `mail` area.
pub struct EmailServiceMail<Admin = EmailRpcClient> {
    admin: Admin,
}

impl<Admin: MailAdmin> EmailServiceMail<Admin> {
    /// Run commands through `admin`, the process's email service client.
    pub fn new(admin: Admin) -> Self {
        Self { admin }
    }
}

impl<Admin: MailAdmin> MailArea for EmailServiceMail<Admin> {
    #[tracing::instrument(
        name = "teammates.admin.mail.forward",
        skip_all,
        fields(error.code = tracing::field::Empty),
        err
    )]
    async fn run(&self, command: MailCommand) -> Result<MailOutcome, AdminError> {
        self.admin
            .run(rpc_command(command))
            .await
            .map(outcome)
            .map_err(admin_error)
    }
}

fn rpc_command(command: MailCommand) -> api::MailCommand {
    match command {
        MailCommand::List {} => api::MailCommand::List,
        MailCommand::Release { agent, confirm } => api::MailCommand::Release { agent, confirm },
        MailCommand::DeleteOrphan { mailbox, confirm } => {
            api::MailCommand::DeleteOrphan { mailbox, confirm }
        }
    }
}

fn outcome(outcome: api::MailOutcome) -> MailOutcome {
    match outcome {
        api::MailOutcome::Mailboxes {
            environment,
            mailboxes,
        } => MailOutcome::Mailboxes {
            environment,
            mailboxes: mailboxes.into_iter().map(mailbox).collect(),
        },
        api::MailOutcome::NothingToRelease => MailOutcome::NothingToRelease,
        api::MailOutcome::Released { mailbox } => MailOutcome::Released { mailbox },
        api::MailOutcome::Deleted { mailbox } => MailOutcome::Deleted { mailbox },
    }
}

fn mailbox(view: api::MailboxView) -> MailboxView {
    MailboxView {
        id: view.id,
        ownership: match view.ownership {
            api::MailboxOwnership::ThisEnvironment { agent } => {
                MailboxOwnership::ThisEnvironment { agent }
            }
            api::MailboxOwnership::OtherEnvironment { environment } => {
                MailboxOwnership::OtherEnvironment { environment }
            }
            api::MailboxOwnership::Orphan => MailboxOwnership::Orphan,
            api::MailboxOwnership::Recording => MailboxOwnership::Recording,
            api::MailboxOwnership::Untagged => MailboxOwnership::Untagged,
        },
        created_at: view.created_at,
        message_count: view.message_count,
        newest_mail: match view.newest_mail {
            api::NewestMail::None => NewestMail::None,
            api::NewestMail::At(at) => NewestMail::At { at },
            api::NewestMail::Unknown => NewestMail::Unknown,
        },
    }
}

/// The control plane's error for email_service's: the kind its code says
/// (email_service answers each `MailAdminRefusal` with its own code) and
/// the operator's message. An error without a code is email_service
/// unreachable or failing.
fn admin_error(error: impl CallError) -> AdminError {
    let Some(code) = error.code() else {
        tracing::error!(error = ?error, "email_service could not be reached");
        return AdminError::Upstream {
            message: "email_service could not be reached".to_owned(),
        };
    };
    tracing::Span::current().record("error.code", <&'static str>::from(code));
    let message = error.message().unwrap_or_default().to_owned();
    match code {
        ErrorCode::InvalidRequest => AdminError::Invalid { message },
        ErrorCode::NotFound => AdminError::NotFound { message },
        ErrorCode::Refused => AdminError::Refused { message },
        ErrorCode::Upstream => AdminError::Upstream { message },
        ErrorCode::Internal => AdminError::Internal,
        // Not codes the `mail` area answers: email_service is failing.
        ErrorCode::Forbidden | ErrorCode::LimitReached | ErrorCode::Unavailable => {
            AdminError::Upstream {
                message: format!("email_service answered {code}"),
            }
        }
    }
}

#[cfg(test)]
mod test;
