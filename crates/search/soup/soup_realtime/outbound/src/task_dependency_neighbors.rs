//! Task dependency fanout through the existing properties read model.

use entity_kind::{Entity, EntityType};
use properties_core::task_dependency_state::TaskDependencyStateRepository;
use rootcause::Report;
use uuid::Uuid;

use soup_realtime_core::ports::TaskDependencyNeighbors;

/// Reuses properties' indexed dependency reads without a second query path.
pub struct PropertiesTaskDependencyNeighbors<R>(pub R);

impl<R: TaskDependencyStateRepository> TaskDependencyNeighbors
    for PropertiesTaskDependencyNeighbors<R>
{
    #[tracing::instrument(skip_all, fields(task_count = task_ids.len()), err)]
    async fn neighbors(
        &self,
        task_ids: &[Uuid],
        only_task_roots: bool,
    ) -> Result<Vec<Entity<'static>>, Report> {
        let ids = self
            .0
            .neighbors(task_ids, only_task_roots)
            .await
            .map_err(|error| rootcause::report!(error))?;
        Ok(ids
            .into_iter()
            .map(|id| EntityType::Document.with_entity_string(id.to_string()))
            .collect())
    }
}
