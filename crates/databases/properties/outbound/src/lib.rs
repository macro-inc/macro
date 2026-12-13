//! Part of `properties`: the outbound adapters behind the core's ports: storage, queues and external clients.

#[cfg(test)]
mod catalog_status_test;
#[cfg(test)]
mod conflicts_test;
#[cfg(test)]
mod definitions_test;
#[cfg(test)]
mod entity_ids_with_properties_test;
pub mod entity_info_queries;
pub mod entity_properties_get_query;
#[cfg(test)]
mod entity_properties_values_test;
pub mod entity_property_queries;
pub mod metadata_queries;
#[cfg(test)]
mod metadata_queries_test;
pub mod notification_service;
#[cfg(test)]
mod options_test;
pub mod permission_queries;
pub mod permission_service;
/// PostgreSQL codecs shared by property storage adapters.
#[doc(hidden)]
pub mod pg_codec;
pub mod properties_pg_repo;
pub mod property_definition_queries;
pub mod property_option_queries;
pub mod query_error;
/// Property values and references that follow a merged record.
pub mod record_merge;
/// The values a record deleted for good held itself.
pub mod record_removal;
pub mod status_catalogs;
pub mod status_facts;
/// Editing personal and team Status catalogs.
pub mod status_options;
pub mod tag_promotion_queries;
#[cfg(test)]
mod tag_promotion_test;
pub mod task_dependency_queries;
pub mod task_property_queries;
pub mod task_settings;
#[cfg(test)]
pub mod test;
pub mod whole_day_dates;

/// Transactional database-owned definition writer.
pub mod database_definition_writer;

/// Transactional database row cell writer.
pub mod database_cell_writer;

/// Transactional database option writer.
pub mod database_option_writer;

/// Indexed task dependency read model.
pub mod task_dependency_state;
