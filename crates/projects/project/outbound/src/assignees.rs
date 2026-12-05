//! Adapter from property assignment commands to the initiative owning service.

use macro_user_id::user_id::MacroUserIdStr;
use project_core::{
    assignees::InitiativeAssignees, models::InitiativeError, ports::InitiativeRepo,
};
use std::{future::Future, pin::Pin};
use {
    properties_core::EditReceipt, properties_core::InitiativeAssigneeService,
    properties_core::PropertiesErr,
};

/// Property-assignment adapter over the owning initiative grant policy.
pub struct InitiativeAssigneeAdapter<R>(InitiativeAssignees<R>);

impl<R> std::fmt::Debug for InitiativeAssigneeAdapter<R> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&self.0, formatter)
    }
}

impl<R: InitiativeRepo> InitiativeAssigneeAdapter<R> {
    /// Compose the property adapter with the initiative repository.
    pub fn new(repo: R) -> Self {
        Self(InitiativeAssignees::new(repo))
    }
}

impl<R: InitiativeRepo> InitiativeAssigneeService for InitiativeAssigneeAdapter<R> {
    fn grant_assignees<'a>(
        &'a self,
        access: &'a EditReceipt,
        users: Vec<MacroUserIdStr<'static>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), PropertiesErr>> + Send + 'a>> {
        Box::pin(async move {
            self.0
                .grant(access, users)
                .await
                .map_err(|error| match error {
                    InitiativeError::Unauthorized => PropertiesErr::PermissionDenied,
                    InitiativeError::NotFound => PropertiesErr::NotFound,
                    InitiativeError::BadRequest(message) => PropertiesErr::Validation(message),
                    other => PropertiesErr::Repo(other.into()),
                })
        })
    }
}
