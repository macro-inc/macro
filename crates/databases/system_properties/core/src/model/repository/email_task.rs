//! A task made from an email thread.

use uuid::Uuid;

/// A task whose Source property names an email thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmailSourceTask {
    /// The task's id.
    pub task_id: String,
    /// The Macro email thread its Source names.
    pub thread_id: Uuid,
    /// The project (initiative) its Project property names, if any.
    pub project_id: Option<Uuid>,
}
