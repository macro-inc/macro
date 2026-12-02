//! Capture a visible project's current fields as a reusable configuration.

#[cfg(test)]
mod test;

use crate::domain::{
    Error, ProjectTemplateConfiguration, PropertyDefault, StarterAssignee, StarterTask,
};
use chrono::{NaiveDate, Utc};
use chrono_tz::Tz;
use entity_access::domain::models::{EntityAccessReceipt, ViewAccessLevel};
use models_properties::{api::SetPropertyValue, service::property_value::PropertyValue};
use std::collections::HashMap;
use system_properties::{StatusOption, SystemPropertyKey};
use task_templates::{
    dates::{MAX_DATE_OFFSET_DAYS, TemplateDate, TemplateDates},
    domain::{PropertyDefault as TaskDefault, TaskTemplateConfiguration},
};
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
    pub data_type: models_properties::DataType,
    /// Definition ownership; database columns are not task/project properties.
    pub owner: models_properties::PropertyOwner,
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
    /// Read one open task's metadata and Markdown.
    fn task(
        &self,
        receipt: &EntityAccessReceipt<ViewAccessLevel>,
        id: &str,
    ) -> impl Future<Output = Result<CapturedTask, Error>> + Send;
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
        let project_dates = dates(start, due, today, start.unwrap_or(today))?;
        let (property_ids, defaults) = values(&project.properties, true);
        let mut configuration = ProjectTemplateConfiguration {
            title: Some(project.title),
            share_with_team: None,
            dates: project_dates,
            property_ids,
            defaults: defaults
                .into_iter()
                .map(|value| PropertyDefault {
                    property_id: value.property_id,
                    value: value.value,
                })
                .collect(),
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
        for (id, properties) in open_tasks {
            let task = self.0.task(&receipt, id).await?;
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
                    title: Some(task.title),
                    share_with_team: None,
                    dates: dates(
                        day(properties, SystemPropertyKey::START_DATE_UUID, zone),
                        day(properties, SystemPropertyKey::DUE_DATE_UUID, zone),
                        start.unwrap_or(today),
                        start.unwrap_or(today),
                    )?,
                    property_ids,
                    defaults,
                    description_markdown: task.markdown,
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
            Some(PropertyValue::Date(value)) => Some(value.at().with_timezone(&zone).date_naive()),
            _ => None,
        })
}

fn dates(
    start: Option<NaiveDate>,
    due: Option<NaiveDate>,
    anchor: NaiveDate,
    due_anchor: NaiveDate,
) -> Result<Option<TemplateDates>, Error> {
    let relative = |date: NaiveDate, base: NaiveDate| -> Result<TemplateDate, Error> {
        let days: i32 = date
            .signed_duration_since(base)
            .num_days()
            .try_into()
            .map_err(|_| Error::Invalid)?;
        if !(-MAX_DATE_OFFSET_DAYS..=MAX_DATE_OFFSET_DAYS).contains(&days) {
            return Err(Error::Invalid);
        }
        Ok(TemplateDate::Relative { days })
    };
    Ok(Some(TemplateDates {
        start: start.map(|date| relative(date, anchor)).transpose()?,
        due: due.map(|date| relative(date, due_anchor)).transpose()?,
    }))
}

fn values(properties: &[CapturedProperty], project: bool) -> (Vec<Uuid>, Vec<TaskDefault>) {
    let mut ids = Vec::new();
    let mut defaults = Vec::new();
    for property in properties {
        if property.metadata
            || property.data_type == models_properties::DataType::Tag
            || matches!(
                property.owner,
                models_properties::PropertyOwner::Database { .. }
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
            defaults.push(TaskDefault {
                property_id: property.id,
                value,
            });
        }
    }
    (ids, defaults)
}
