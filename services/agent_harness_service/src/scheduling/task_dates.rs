//! The task date timer (`crates/projects/tasks/task_date_firings`) in this process: its
//! property consumer, its sweep on every instance, and the reads it needs.
//! Routines' "Task is due" and "Task starts" are its handler.

use std::sync::Arc;

use bots_outbound::pg_bots_repo::PgBotsRepo;
use chrono_tz::Tz;
use document_sub_type::DocumentSubType;
use documents_core::ports::DocumentRepo as _;
use documents_outbound::pg_document_repo::PgDocumentRepo;
use macro_user_id::user_id::MacroUserIdStr;
use properties_core::PropertiesRepo as _;
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use rootcause::Report;
use system_properties_core::model::SystemPropertyKey;
use uuid::Uuid;
use {
    task_date_firings_core::models::CurrentTask, task_date_firings_core::models::TaskDate,
    task_date_firings_core::models::TaskDateKind,
};
use {task_date_firings_core::ports::CurrentTasks, task_date_firings_core::ports::OwnerZones};

use crate::routine_code::OwnerTimeZones;

/// A task read as the system, by id: its document row and two of its
/// properties, each through its unique key.
pub(crate) struct PgCurrentTasks {
    documents: PgDocumentRepo<PgBotsRepo>,
    properties: properties_outbound::properties_pg_repo::PropertiesPgRepo,
}

impl PgCurrentTasks {
    pub(crate) fn new(
        documents: PgDocumentRepo<PgBotsRepo>,
        properties: properties_outbound::properties_pg_repo::PropertiesPgRepo,
    ) -> Self {
        Self {
            documents,
            properties,
        }
    }

    async fn value(&self, task_id: &str, property: Uuid) -> Result<Option<PropertyValue>, Report> {
        self.properties
            .get_entity_property_value(task_id, EntityType::Task, property)
            .await
            .map_err(|error| rootcause::report!("task property unreadable: {error}"))
    }
}

impl CurrentTasks for PgCurrentTasks {
    #[tracing::instrument(name = "task_date.read_task", err, skip_all)]
    async fn current(
        &self,
        task_id: Uuid,
        kind: TaskDateKind,
    ) -> Result<Option<CurrentTask>, Report> {
        let id = task_id.to_string();
        let document = match self.documents.get_basic_document(&id).await {
            Ok(document) => document,
            Err(sqlx::Error::RowNotFound) => return Ok(None),
            Err(error) => return Err(Report::new(error).into_dynamic()),
        };
        if document.sub_type != Some(DocumentSubType::Task) {
            return Ok(None);
        }
        let status = match self.value(&id, SystemPropertyKey::STATUS_UUID).await? {
            Some(PropertyValue::SelectOption(options)) if options.len() == 1 => {
                options.first().copied()
            }
            _ => None,
        };
        let status_category = if let Some(option_id) = status {
            self.properties
                .get_property_option(option_id)
                .await
                .map_err(|error| rootcause::report!("task status metadata unreadable: {error}"))?
                .and_then(|option| option.status_metadata)
                .map(|status| status.category)
        } else {
            None
        };
        let date = match self.value(&id, kind.property()).await? {
            Some(PropertyValue::Date(value)) => Some(TaskDate::from(value)),
            _ => None,
        };
        Ok(Some(CurrentTask {
            owner: document.owner,
            trashed: document.deleted_at.is_some(),
            status_category,
            date,
        }))
    }
}

/// Owners' zones from their primary calendars, as routines' code steps read
/// them.
pub(crate) struct CalendarOwnerZones(pub(crate) Arc<dyn OwnerTimeZones>);

impl OwnerZones for CalendarOwnerZones {
    async fn zone(&self, owner: &MacroUserIdStr<'static>) -> Option<Tz> {
        let zone = self.0.time_zone(owner).await?;
        zone.parse()
            .inspect_err(|_| tracing::warn!("owner's calendar zone is not an IANA zone"))
            .ok()
    }
}
