//! Adapt the forms repository port to the collaboration form-id lookup.

use std::sync::Arc;

use collab_surface_core::ports::FormIds;
use forms_core::models::FormId;
use forms_core::ports::FormsRepo;
use uuid::Uuid;

/// The forms domain's ids, as collab surfaces ask for them, read through
/// the forms repository port: a form's id is its surface's id, so the
/// public surface API never takes one.
pub struct RepositoryFormIds<Repository> {
    repository: Arc<Repository>,
}

impl<Repository> RepositoryFormIds<Repository> {
    /// Answer from the composition root's forms repository.
    pub fn new(repository: Arc<Repository>) -> Self {
        Self { repository }
    }
}

impl<Repository: FormsRepo> FormIds for RepositoryFormIds<Repository> {
    async fn is_form_id(&self, id: Uuid) -> Result<bool, rootcause::Report> {
        Ok(self
            .repository
            .form(FormId::from_uuid(id))
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())?
            .is_some())
    }
}
