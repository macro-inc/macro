//! Look up a task's project through the owner of its system property.

use rootcause::prelude::{Report, ResultExt as _};
use system_properties::SystemPropertiesService;

use crate::domain::ports::TaskInitiativeLookup;

/// Read project IDs through the existing system-properties service.
pub struct SystemPropertyTaskInitiativeLookup<T>(pub T);

impl<T: SystemPropertiesService> TaskInitiativeLookup for SystemPropertyTaskInitiativeLookup<T> {
    #[tracing::instrument(skip(self), err)]
    async fn initiative_of(&self, task_id: &str) -> Result<Option<String>, Report> {
        let initiatives = self
            .0
            .task_projects(vec![task_id.to_owned()])
            .await
            .context("resolving the initiative affected by task progress")
            .map_err(Report::into_dynamic)?;
        Ok(initiatives.get(task_id).map(ToString::to_string))
    }
}
