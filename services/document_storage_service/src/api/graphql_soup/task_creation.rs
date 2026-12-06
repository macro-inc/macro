//! The GraphQL `createTask` mutation's host: the documents create path, run
//! as the request's creation principal.

use std::sync::Arc;

use complete_graph::{NewGraphqlTask, TaskCreation, TaskCreationError, TaskCreationFuture};
use documents_hex::domain::models::{CreateTaskRequest, DocumentError, PropertyInput};
use documents_hex::inbound::axum_router::create_task::{TaskCreateOnce, create_task_once};
use documents_hex::outbound::pg_task_creation_leases::PgTaskCreationLeases;
use entity_access::domain::models::MemberTeamRole;
use entity_access::inbound::axum_extractors::{ExtractorError, user_team_receipt};
use macro_authorization::MacroUserAuthentication;
use model_owner::CreationPrincipal;
use tracing::Instrument;

use crate::api::context::{DocumentsState, EntityAccessService};

/// Creates tasks for one authenticated GraphQL request.
pub(super) struct DssTaskCreation {
    /// The documents create path.
    documents: DocumentsState,
    /// Admits one attempt per task id at a time.
    leases: PgTaskCreationLeases,
    /// Resolves the caller's team, as the REST create does.
    access: Arc<EntityAccessService>,
    /// Who the request creates as.
    principal: CreationPrincipal,
}

impl DssTaskCreation {
    /// Create as `user`, crediting the agent its token was signed for, as the
    /// REST create's principal does for a user.
    pub(super) fn new(
        documents: DocumentsState,
        leases: PgTaskCreationLeases,
        access: Arc<EntityAccessService>,
        user: &MacroUserAuthentication,
    ) -> Self {
        let principal = match user.agent_id {
            Some(bot) => CreationPrincipal::BotForUser {
                bot,
                user: user.macro_user_id.clone(),
            },
            None => CreationPrincipal::User(user.macro_user_id.clone()),
        };
        Self {
            documents,
            leases,
            access,
            principal,
        }
    }
}

impl TaskCreation for DssTaskCreation {
    fn create_task(&self, task: NewGraphqlTask) -> TaskCreationFuture<'_> {
        Box::pin(async move {
            let user =
                self.principal.user().cloned().ok_or_else(|| {
                    TaskCreationError::Forbidden("a user must create tasks".into())
                })?;
            let team = user_team_receipt::<MemberTeamRole, _>(self.access.as_ref(), user)
                .await
                .map_err(|error| match error {
                    ExtractorError::Unauthorized => {
                        TaskCreationError::Forbidden("team access was refused".into())
                    }
                    error => {
                        TaskCreationError::Internal(rootcause::Report::new(error).into_dynamic())
                    }
                })?;
            let property_values = (!task.property_values.is_empty()).then(|| {
                task.property_values
                    .into_iter()
                    .map(|(property_id, value)| PropertyInput { property_id, value })
                    .collect()
            });
            let request = CreateTaskRequest {
                task_name: task.name,
                markdown: task.markdown,
                project_id: None,
                team_id: None,
                property_values,
                pinned_property_definition_ids: task.pinned_property_definition_ids,
                share_with_team: task
                    .share_with_team
                    .unwrap_or_else(agent_correlation::context::may_share),
            };
            // The create runs on its own task, so it finishes when the request
            // is dropped (a page reload) and the task does not wait, pending,
            // for a retry to finish it.
            let documents = self.documents.clone();
            let leases = self.leases.clone();
            let principal = self.principal.clone();
            let id = task.id;
            let create = async move {
                create_task_once(&documents, &leases, &principal, team, id, request).await
            };
            let outcome = match tokio::spawn(agent_correlation::context::capture(
                create.in_current_span(),
            ))
            .await
            {
                Ok(outcome) => outcome.map_err(creation_error)?,
                // A panic unwinds the request as it would have inline, never recovered (CS-57).
                Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
                Err(error) => {
                    return Err(TaskCreationError::Internal(
                        rootcause::Report::new(error).into_dynamic(),
                    ));
                }
            };
            match outcome {
                TaskCreateOnce::Created | TaskCreateOnce::Replayed => Ok(()),
                TaskCreateOnce::StillRunning => Err(TaskCreationError::StillRunning),
            }
        })
    }
}

/// Map a documents refusal to what the mutation reports.
fn creation_error(error: DocumentError) -> TaskCreationError {
    match error {
        DocumentError::Conflict(_) => TaskCreationError::Conflict,
        DocumentError::BadRequest(message) => TaskCreationError::Invalid(message),
        DocumentError::NameTooLong { max } => {
            TaskCreationError::Invalid(format!("the task name is longer than {max} characters"))
        }
        DocumentError::NotFound(_) => {
            TaskCreationError::Invalid("a property or option in the task was not found".into())
        }
        DocumentError::Forbidden(message) => TaskCreationError::Forbidden(message),
        DocumentError::Unauthorized => {
            TaskCreationError::Forbidden("the task can't be created with these values".into())
        }
        error => TaskCreationError::Internal(rootcause::Report::new(error).into_dynamic()),
    }
}
