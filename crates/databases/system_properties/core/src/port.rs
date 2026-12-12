//! Port definitions for system properties.
//!
//! These traits define the interfaces that the domain layer uses.
//! Implementations live in the outbound module.

use uuid::Uuid;

use crate::model::SystemPropertyError;

/// Repository trait for system property database operations.
///
/// This trait abstracts the database layer, allowing for different implementations
/// (e.g., PostgreSQL, mock for testing).
pub trait SystemPropertiesRepository: Clone + Send + Sync + 'static {
    /// Bulk upsert property rows in a single query.
    fn bulk_upsert_properties(
        &self,
        rows: Vec<crate::model::PropertyRow>,
    ) -> impl Future<Output = Result<(), SystemPropertyError>> + Send;

    /// Insert property rows, leaving any existing values unchanged.
    fn bulk_insert_properties_if_absent(
        &self,
        rows: Vec<crate::model::PropertyRow>,
    ) -> impl Future<Output = Result<(), SystemPropertyError>> + Send;

    /// Copy all task properties from one entity to another.
    fn copy_task_properties(
        &self,
        from_task_id: &str,
        to_task_id: &str,
    ) -> impl Future<Output = Result<(), SystemPropertyError>> + Send;

    /// Sets the task's Status to the option of its catalog named `status`
    /// (case-insensitive; see `task_catalog_status_option_by_name`).
    /// [`SystemPropertyError::Validation`] when nothing has the name.
    fn update_task_status(
        &self,
        task_id: &str,
        status: &str,
    ) -> impl Future<Output = Result<(), SystemPropertyError>> + Send;

    /// Tasks whose Project property names `project_id`, in id order: the
    /// first `limit` of them, or all when `limit` is absent. A read with a
    /// limit runs under a five-second statement timeout.
    fn project_task_ids(
        &self,
        project_id: Uuid,
        limit: Option<u32>,
    ) -> impl Future<Output = Result<Vec<String>, SystemPropertyError>> + Send;

    /// The project each listed task's Project property names, as raw ids;
    /// tasks without a project are absent.
    fn task_projects(
        &self,
        task_ids: &[String],
    ) -> impl Future<Output = Result<Vec<(String, String)>, SystemPropertyError>> + Send;
}
