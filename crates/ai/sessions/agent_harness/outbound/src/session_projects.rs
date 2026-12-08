//! A session's project, as the initiative domain knows it.
//!
//! Whether the owner may view a project belongs to entity access, and its name to the
//! initiative domain; this adapter only translates between them and the session's port.

use std::sync::Arc;

use entity_access_core::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;
use project_core::lookup::InitiativeReader;
use project_core::models::{InitiativeError, InitiativeId};
use {
    entity_access_core::models::AccessError, entity_access_core::models::EntityType,
    entity_access_core::models::ViewAccessLevel,
};

use {
    agent_session_core::session_project::ProjectDirectory,
    agent_session_core::session_project::ProjectFacts,
    agent_session_core::session_project::ProjectId,
    agent_session_core::session_project::SessionProjectError,
};

#[cfg(test)]
mod test;

/// [`ProjectDirectory`] over the initiative reader, checked with entity access.
pub struct InitiativeProjectDirectory<Access> {
    initiatives: Arc<dyn InitiativeReader>,
    access: Arc<Access>,
}

impl<Access> InitiativeProjectDirectory<Access> {
    /// Read projects through `initiatives` after `access` grants the viewer a view receipt.
    pub fn new(initiatives: Arc<dyn InitiativeReader>, access: Arc<Access>) -> Self {
        Self {
            initiatives,
            access,
        }
    }
}

impl<Access: EntityAccessService> ProjectDirectory for InitiativeProjectDirectory<Access> {
    async fn project(
        &self,
        viewer: &MacroUserIdStr<'static>,
        project: ProjectId,
    ) -> Result<ProjectFacts, SessionProjectError> {
        self.access
            .generate_entity_access_receipt::<ViewAccessLevel>(
                viewer,
                None,
                &project.as_uuid().to_string(),
                EntityType::Initiative,
            )
            .await
            .map_err(access_error)?;
        let initiative = self
            .initiatives
            .read_basic(InitiativeId::from_uuid(project.as_uuid()))
            .await
            .map_err(initiative_error)?
            .ok_or(SessionProjectError::ProjectNotFound)?;
        Ok(ProjectFacts {
            id: project,
            name: initiative.name,
        })
    }
}

/// A hidden project and a missing one are the same answer.
fn access_error(error: AccessError) -> SessionProjectError {
    match error {
        AccessError::Unauthorized
        | AccessError::UnauthorizedWithMessage(_)
        | AccessError::NotFound(_) => SessionProjectError::ProjectNotFound,
        AccessError::BadRequest(_) => SessionProjectError::InvalidProjectReference,
        AccessError::Unavailable(report) | AccessError::Internal(report) => {
            SessionProjectError::Unavailable(report)
        }
    }
}

fn initiative_error(error: InitiativeError) -> SessionProjectError {
    match error {
        InitiativeError::NotFound | InitiativeError::Unauthorized => {
            SessionProjectError::ProjectNotFound
        }
        other => SessionProjectError::Unavailable(rootcause::report!("{other}")),
    }
}
