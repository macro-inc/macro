//! email_service's `POST /internal/admin/mail`: the teammates control
//! plane's `mail` area, which the harness forwards here because this service
//! holds the provider key. A [`MailCommand`] in, a [`MailOutcome`] out, or
//! a [`MailAdminRefusal`] with its status, which the harness maps to the
//! control plane's error. Internal callers only.

#[cfg(test)]
mod test;

use std::sync::Arc;

use agent_mailbox_core::admin::{AgentMailboxRecords, MailboxAdmin, MailboxAdminError};
use agent_mailbox_core::models::AgentMailboxError;
use agent_mailbox_core::ports::{MailProvider, MailboxInventory};
use axum::extract::rejection::JsonRejection;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use axum::{Json, Router};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState,
};

use agent_mailbox_core::admin::{
    AgentMailboxRecords, MailAdminRefusal, MailCommand, MailOutcome, MailboxAdmin,
    MailboxAdminError,
};
use agent_mailbox_core::models::AgentMailboxError;
use agent_mailbox_core::ports::{MailProvider, MailboxInventory};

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
        // `MAIL_ADMIN_PATH`, written out for the email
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
) -> Result<Json<MailOutcome>, RefusalResponse>
where
    Records: AgentMailboxRecords,
    Provider: MailProvider + MailboxInventory,
    Auth: MacroAuthorizationService,
{
    let Json(command) = command.map_err(|rejection| {
        RefusalResponse(MailAdminRefusal::Invalid {
            message: rejection.body_text(),
        })
    })?;
    state
        .admin
        .run(command)
        .await
        .map(Json)
        .map_err(|error| RefusalResponse(refusal(error)))
}

/// A [`MailAdminRefusal`] as a response, with the status the control plane
/// answers the same error with.
struct RefusalResponse(MailAdminRefusal);

impl IntoResponse for RefusalResponse {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            MailAdminRefusal::Invalid { .. } => StatusCode::BAD_REQUEST,
            MailAdminRefusal::NotFound { .. } => StatusCode::NOT_FOUND,
            MailAdminRefusal::Refused { .. } => StatusCode::UNPROCESSABLE_ENTITY,
            MailAdminRefusal::Upstream { .. } => StatusCode::BAD_GATEWAY,
            MailAdminRefusal::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, Json(self.0)).into_response()
    }
}

/// The refusal for a mail command's error. A provider or service failure is
/// logged here and answered by kind only.
fn refusal(error: MailboxAdminError) -> MailAdminRefusal {
    let message = error.to_string();
    match error {
        MailboxAdminError::Unconfirmed => MailAdminRefusal::Invalid { message },
        MailboxAdminError::NoSuchMailbox(_) => MailAdminRefusal::NotFound { message },
        MailboxAdminError::NotAnOrphan { .. } | MailboxAdminError::StillSeated => {
            MailAdminRefusal::Refused { message }
        }
        MailboxAdminError::Provider(error) => {
            tracing::error!(error = ?error, "the mail provider failed");
            MailAdminRefusal::Upstream {
                message: "the mail provider failed".to_owned(),
            }
        }
        MailboxAdminError::Mailboxes(AgentMailboxError::KeyRefused) => {
            tracing::error!("the mail provider refused this deployment's key");
            MailAdminRefusal::Upstream {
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
            MailAdminRefusal::Upstream {
                message:
                    "the release did not finish (the provider failed or a create raced it): retry"
                        .to_owned(),
            }
        }
        MailboxAdminError::Mailboxes(error) => {
            tracing::error!(error = ?error, "the mailbox service failed");
            MailAdminRefusal::Internal
        }
    }
}
