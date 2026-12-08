//! Capture a visible project's current fields as a reusable configuration.

#[cfg(test)]
mod test;

use crate::{Error, ProjectTemplateConfiguration, StarterAssignee, StarterTask};
use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use entity_access_core::models::{EntityAccessReceipt, ViewAccessLevel};
use entity_templates::{configuration::PropertyDefault, dates::capture_dates};
use properties_types::{api::SetPropertyValue, service::property_value::PropertyValue};
use std::collections::HashMap;
use system_properties_core::model::{StatusOption, SystemPropertyKey};
use task_templates_core::TaskTemplateConfiguration;
use uuid::Uuid;

/// One attached, viewer-visible property.
#[derive(Clone)]
pub struct CapturedProperty {
    /// Definition identity.
    pub id: Uuid,
    /// Whether the definition accepts multiple values.
    pub multi: bool,
    /// Read-only metadata is not a creation default.
    pub metadata: bool,
    /// Type used to exclude tag sets from ordinary property defaults.
    pub data_type: properties_types::DataType,
    /// Definition ownership; database columns are not task/project properties.
    pub owner: properties_types::PropertyOwner,
    /// Current value, if any.
    pub value: Option<PropertyValue>,
}

/// Project data read by the owning services.
pub struct CapturedProject {
    /// Current title.
    pub title: String,
    /// Current internal Markdown.
    pub markdown: String,
    /// Attached properties.
    pub properties: Vec<CapturedProperty>,
    /// Visible task identities in the project's order.
    pub task_ids: Vec<String>,
}

/// Task fields read only after the domain accepts the open-task count.
pub struct CapturedTask {
    /// Current title.
    pub title: String,
    /// Current internal Markdown.
    pub markdown: String,
}

/// Read capabilities delegated to initiative, document, and property services.
pub trait Source: Send + Sync {
    /// Load an authorized project and its visible task identities.
    fn project(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<CapturedProject, Error>> + Send;
    /// Batch-read task properties with the same viewer's access.
    fn task_properties(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        ids: &[String],
    ) -> impl Future<Output = Result<HashMap<String, Vec<CapturedProperty>>, Error>> + Send;
    /// Batch-read open tasks' metadata and Markdown with the same viewer's
    /// access, keyed by task id.
    fn tasks(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        ids: &[String],
    ) -> impl Future<Output = Result<HashMap<String, CapturedTask>, Error>> + Send;
}

/// Stateless capture policy over owning-service reads.
pub struct Service<S>(pub S);

impl<S: Source> Service<S> {
    /// Capture a configuration without creating a template.
    #[tracing::instrument(skip_all, err)]
    pub async fn capture(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        time_zone: &str,
    ) -> Result<ProjectTemplateConfiguration, Error> {
        let zone: Tz = time_zone.parse().map_err(|_| Error::Invalid)?;
        let today = Utc::now().with_timezone(&zone).date_naive();
        let project = self.0.project(receipt.clone()).await?;
        let task_properties = self.0.task_properties(&receipt, &project.task_ids).await?;
        let start = day(
            &project.properties,
            SystemPropertyKey::START_DATE_UUID,
            zone,
        );
        let due = day(&project.properties, SystemPropertyKey::DUE_DATE_UUID, zone);
        let project_dates = Some(
            capture_dates(start, due, today, start.unwrap_or(today)).map_err(|_| Error::Invalid)?,
        );
        let (property_ids, defaults) = values(&project.properties, true);
        let mut configuration = ProjectTemplateConfiguration {
            title: Some(project.title),
            share_with_team: None,
            dates: project_dates,
            property_ids,
            defaults,
            description_markdown: project.markdown,
            starter_tasks: Vec::new(),
        };
        let mut open_tasks = Vec::new();
        for id in &project.task_ids {
            let properties = task_properties.get(id).ok_or(Error::Invalid)?;
            let completed = properties.iter().any(|property| {
                property.id == SystemPropertyKey::STATUS_UUID
                    && matches!(&property.value, Some(PropertyValue::SelectOption(options)) if options.contains(&StatusOption::COMPLETED_UUID))
            });
            if !completed {
                open_tasks.push((id, properties));
            }
        }
        if open_tasks.len() > 100 {
            return Err(Error::Invalid);
        }
        let open_ids: Vec<String> = open_tasks.iter().map(|(id, _)| (*id).clone()).collect();
        let tasks = self.0.tasks(&receipt, &open_ids).await?;
        for (id, properties) in open_tasks {
            let task = tasks.get(id).ok_or(Error::Invalid)?;
            let (property_ids, defaults) = values(properties, false);
            let assignee = properties
                .iter()
                .find(|property| property.id == SystemPropertyKey::ASSIGNEES_UUID)
                .and_then(|property| match &property.value {
                    Some(PropertyValue::EntityRef(references)) => {
                        references.first().map(|reference| StarterAssignee::Person {
                            user_id: reference.entity_id.clone(),
                        })
                    }
                    _ => None,
                })
                .unwrap_or(StarterAssignee::Unassigned);
            configuration.starter_tasks.push(StarterTask {
                task_template_id: None,
                configuration: TaskTemplateConfiguration {
                    title: Some(task.title.clone()),
                    share_with_team: None,
                    dates: Some(
                        capture_dates(
                            day(properties, SystemPropertyKey::START_DATE_UUID, zone),
                            day(properties, SystemPropertyKey::DUE_DATE_UUID, zone),
                            start.unwrap_or(today),
                            start.unwrap_or(today),
                        )
                        .map_err(|_| Error::Invalid)?,
                    ),
                    property_ids,
                    defaults,
                    description_markdown: task.markdown.clone(),
                },
                assignee,
            });
        }
        configuration.validate()?;
        Ok(configuration)
    }
}

fn day(properties: &[CapturedProperty], id: Uuid, zone: Tz) -> Option<NaiveDate> {
    properties
        .iter()
        .find(|property| property.id == id)
        .and_then(|property| match &property.value {
            Some(PropertyValue::Date(value)) => Some(value.day_in(zone)),
            _ => None,
        })
}

fn values(properties: &[CapturedProperty], project: bool) -> (Vec<Uuid>, Vec<PropertyDefault>) {
    let mut ids = Vec::new();
    let mut defaults = Vec::new();
    for property in properties {
        if property.metadata
            || property.data_type == properties_types::DataType::Tag
            || matches!(
                property.owner,
                properties_types::PropertyOwner::Database { .. }
            )
        {
            continue;
        }
        ids.push(property.id);
        if [
            SystemPropertyKey::START_DATE_UUID,
            SystemPropertyKey::DUE_DATE_UUID,
        ]
        .contains(&property.id)
            || (!project
                && [
                    SystemPropertyKey::PROJECT_UUID,
                    SystemPropertyKey::ASSIGNEES_UUID,
                ]
                .contains(&property.id))
        {
            continue;
        }
        if let Some(value) = &property.value {
            let value = match value {
                PropertyValue::Bool(value) => SetPropertyValue::Boolean { value: *value },
                PropertyValue::Num(value) => SetPropertyValue::Number { value: *value },
                PropertyValue::Str(value) => SetPropertyValue::String {
                    value: value.clone(),
                },
                PropertyValue::Date(value) => SetPropertyValue::Date {
                    value: value.at(),
                    has_time: value.has_time(),
                    time_zone: None,
                },
                PropertyValue::DateRange(value) => SetPropertyValue::DateRange { value: *value },
                PropertyValue::SelectOption(options) if property.multi => {
                    SetPropertyValue::MultiSelectOption {
                        option_ids: options.clone(),
                    }
                }
                PropertyValue::SelectOption(options) => {
                    let Some(option_id) = options.first() else {
                        continue;
                    };
                    SetPropertyValue::SelectOption {
                        option_id: *option_id,
                    }
                }
                PropertyValue::EntityRef(references) if property.multi => {
                    SetPropertyValue::MultiEntityReference {
                        references: references.clone(),
                    }
                }
                PropertyValue::EntityRef(references) => {
                    let Some(reference) = references.first() else {
                        continue;
                    };
                    SetPropertyValue::EntityReference {
                        reference: reference.clone(),
                    }
                }
                PropertyValue::Link(urls) if property.multi => {
                    SetPropertyValue::MultiLink { urls: urls.clone() }
                }
                PropertyValue::Link(urls) => {
                    let Some(url) = urls.first() else { continue };
                    SetPropertyValue::Link { url: url.clone() }
                }
            };
            defaults.push(PropertyDefault {
                property_id: property.id,
                value,
            });
        }
    }
    (ids, defaults)
}
