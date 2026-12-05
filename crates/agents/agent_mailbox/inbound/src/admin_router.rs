//! email_service's `POST /internal/admin/mail`: the teammates control
//! plane's `mail` area, which the harness forwards here because this service
//! holds the provider key. A [`MailCommand`] in, a [`MailOutcome`] out, or
//! the control plane's [`AdminError`] with its status. Internal callers only.

#[cfg(test)]
mod test;

use std::sync::Arc;

use agent_mailbox_core::admin::{AgentMailboxRecords, MailboxAdmin, MailboxAdminError};
use agent_mailbox_core::models::AgentMailboxError;
use agent_mailbox_core::ports::{MailProvider, MailboxInventory};
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, State};
use axum::routing::post;
use axum::{Json, Router};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState,
};
use teammates_control_core::AdminError;
use teammates_control_core::areas::mail::{MailCommand, MailOutcome};
use teammates_control_inbound::admin_router::AdminErrorResponse;

/// Router state.
pub struct MailAdminRouterState<Records, Provider, Auth> {
    /// The operator's mail commands.
    pub admin: Arc<MailboxAdmin<Records, Provider>>,
    /// State for request authorization.
    pub authorization_state: MacroAuthorizationState<Auth>,
}

impl<Records, Provider, Auth> Clone for MailAdminRouterState<Records, Provider, Auth> {
    fn clone(&self) -> Self {
        Self {
            admin: Arc::clone(&self.admin),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Records, Provider, Auth> FromRef<MailAdminRouterState<Records, Provider, Auth>>
    for MacroAuthorizationState<Auth>
{
    fn from_ref(state: &MailAdminRouterState<Records, Provider, Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `POST /internal/admin/mail`.
pub fn mail_admin_router<Records, Provider, Auth, State2>(
    state: MailAdminRouterState<Records, Provider, Auth>,
) -> Router<State2>
where
    Records: AgentMailboxRecords,
    Provider: MailProvider + MailboxInventory,
    Auth: MacroAuthorizationService,
    State2: Send + Sync + 'static,
{
    Router::new()
        // `teammates_control`'s `MAIL_ADMIN_PATH`, written out for the email
        // coverage list, which reads only literal paths; the tests send to the
        // const.
        .route("/internal/admin/mail", post(run::<Records, Provider, Auth>))
        .with_state(state)
}

/// Run one operator mail command.
async fn run<Records, Provider, Auth>(
    State(state): State<MailAdminRouterState<Records, Provider, Auth>>,
    _internal: MacroAuthorizationExtractor<Auth, InternalOnly>,
    command: Result<Json<MailCommand>, JsonRejection>,
) -> Result<Json<MailOutcome>, AdminErrorResponse>
where
    Records: AgentMailboxRecords,
    Provider: MailProvider + MailboxInventory,
    Auth: MacroAuthorizationService,
{
    let Json(command) = command.map_err(|rejection| {
        AdminErrorResponse(AdminError::Invalid {
            message: rejection.body_text(),
        })
    })?;
    state
        .admin
        .run(command)
        .await
        .map(Json)
        .map_err(|error| AdminErrorResponse(admin_error(error)))
}

/// The control plane's refusal for a mail command's error. A provider or
/// service failure is logged here and answered by kind only.
fn admin_error(error: MailboxAdminError) -> AdminError {
    let message = error.to_string();
    match error {
        MailboxAdminError::Unconfirmed => AdminError::Invalid { message },
        MailboxAdminError::NoSuchMailbox(_) => AdminError::NotFound { message },
        MailboxAdminError::NotAnOrphan { .. } | MailboxAdminError::StillSeated => {
            AdminError::Refused { message }
        }
        MailboxAdminError::Provider(error) => {
            tracing::error!(error = ?error, "the mail provider failed");
            AdminError::Upstream {
                message: "the mail provider failed".to_owned(),
            }
        }
        MailboxAdminError::Mailboxes(AgentMailboxError::KeyRefused) => {
            tracing::error!("the mail provider refused this deployment's key");
            AdminError::Upstream {
                message: "the mail provider refused this deployment's key".to_owned(),
            }
        }
        MailboxAdminError::Mailboxes(
            AgentMailboxError::Unavailable
            | AgentMailboxError::Rejected
            | AgentMailboxError::MailboxLimit,
        ) => {
            tracing::warn!(
                error.kind = "mailboxes_unavailable",
                "the release did not finish"
            );
            AdminError::Upstream {
                message:
                    "the release did not finish (the provider failed or a create raced it): retry"
                        .to_owned(),
            }
        }
        MailboxAdminError::Mailboxes(error) => {
            tracing::error!(error = ?error, "the mailbox service failed");
            AdminError::Internal
        }
    }
}
