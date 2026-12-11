//! Compose project templates with the primary-backed Teams membership.

use activity_core::Attribution;
use chrono_tz::Tz;
use model_owner::CreationPrincipal;
use permissions_types::share_permission::InitialLinkShare;
use project_core::models::InitiativeId;
use properties_core::ports::WholeDayDates;
use properties_types::{EntityReference, EntityType, api::SetPropertyValue};
use system_properties_core::model::{StatusCategory, SystemPropertyKey};
use task_templates_core::TaskTemplateConfiguration;
use uuid::Uuid;
use {
    documents_core::create::MarkdownSubtype, documents_core::create::NewDocumentMetadata,
    documents_core::create::NewMarkdownTextDocument, documents_core::models::PropertyInput,
};
use {
    project_templates_core::Service, project_templates_core::application,
    project_templates_core::application::ApplyRequest,
    project_templates_core::application::ApplyResponse,
    project_templates_core::application::Entities,
    project_templates_core::application::PreparedProject,
    project_templates_core::application::PreparedTask,
    project_templates_core::application::TaskConfigurations,
    project_templates_outbound::PgProjectTemplates,
    project_templates_outbound::application::PgProjectApplications,
};

use crate::api::context::{DocumentsState, InitiativeServiceType};

pub fn service(
    pool: sqlx::PgPool,
) -> Service<PgProjectTemplates, super::task_templates::TeamsMembership> {
    Service::new(
        PgProjectTemplates(pool.clone()),
        super::task_templates::membership(pool),
    )
}

struct Configurations(sqlx::PgPool);

impl TaskConfigurations for Configurations {
    type Err = task_templates_core::Error;

    async fn resolve(
        &self,
        user: &str,
        id: Uuid,
    ) -> Result<Option<TaskTemplateConfiguration>, Self::Err> {
        match super::task_templates::service(self.0.clone())
            .get(user, id)
            .await
        {
            Ok(template) => Ok(Some(template.configuration)),
            Err(task_templates_core::Error::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

struct ProjectEntities<'a> {
    initiative: &'a InitiativeServiceType,
    documents: &'a DocumentsState,
    principal: &'a CreationPrincipal,
    zone: Tz,
}

fn calendar_date(
    task: &PreparedTask,
    date: chrono::NaiveDate,
    zone: Tz,
) -> anyhow::Result<SetPropertyValue> {
    Ok(SetPropertyValue::Date {
        value: application::whole_day(date, zone, task.calendar_days)?,
        has_time: false,
        time_zone: None,
    })
}

fn task_properties(task: &PreparedTask, zone: Tz) -> anyhow::Result<Vec<PropertyInput>> {
    let mut values: Vec<_> = task
        .configuration
        .defaults
        .iter()
        .filter(|default| {
            ![
                SystemPropertyKey::PROJECT_UUID,
                SystemPropertyKey::ASSIGNEES_UUID,
                SystemPropertyKey::START_DATE_UUID,
                SystemPropertyKey::DUE_DATE_UUID,
            ]
            .contains(&default.property_id)
        })
        .map(|default| PropertyInput {
            property_id: default.property_id.to_string(),
            value: default.value.clone(),
        })
        .collect();
    values.push(PropertyInput {
        property_id: SystemPropertyKey::PROJECT_UUID.to_string(),
        value: SetPropertyValue::EntityReference {
            reference: EntityReference {
                entity_id: task.project_id.to_string(),
                entity_type: EntityType::Initiative,
                specific_message_id: None,
            },
        },
    });
    let references = match &task.assignee {
        project_templates_core::StarterAssignee::Person { user_id } => vec![EntityReference {
            entity_id: user_id.clone(),
            entity_type: EntityType::User,
            specific_message_id: None,
        }],
        project_templates_core::StarterAssignee::Unassigned => Vec::new(),
        project_templates_core::StarterAssignee::Lead => {
            return Err(anyhow::anyhow!("unresolved project lead"));
        }
    };
    values.push(PropertyInput {
        property_id: SystemPropertyKey::ASSIGNEES_UUID.to_string(),
        value: SetPropertyValue::MultiEntityReference { references },
    });
    for (id, date) in [
        (SystemPropertyKey::START_DATE_UUID, task.start),
        (SystemPropertyKey::DUE_DATE_UUID, task.due),
    ] {
        // Untagged defaults keep their absolute instants and original time precision.
        let legacy_date = if task.configuration.dates.is_none() {
            task.configuration.defaults.iter().find(|default| {
                default.property_id == id && matches!(&default.value, SetPropertyValue::Date { .. })
            })
        } else {
            None
        };
        let value = match legacy_date {
            Some(default) => Some(default.value.clone()),
            None => date
                .map(|date| calendar_date(task, date, zone))
                .transpose()?,
        };
        if let Some(value) = value {
            values.push(PropertyInput {
                property_id: id.to_string(),
                value,
            });
        }
    }
    Ok(values)
}

impl Entities for ProjectEntities<'_> {
    type Err = std::io::Error;

    async fn create_project(
        &self,
        project: &PreparedProject,
        attribution: &Attribution,
    ) -> Result<(), Self::Err> {
        let user = self
            .principal
            .user()
            .ok_or_else(|| std::io::Error::other("project creation requires a user"))?;
        self.initiative
            .create_imported(
                user,
                project.input.clone(),
                attribution.clone(),
                InitiativeId::from_uuid(project.id),
                InitialLinkShare::EntityDefault,
            )
            .await
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(())
    }

    #[tracing::instrument(skip_all, fields(starter_count = tasks.len()), err)]
    async fn create_tasks(
        &self,
        tasks: &[PreparedTask],
        _attribution: &Attribution,
    ) -> Result<Vec<Uuid>, Self::Err> {
        let mut created = Vec::new();
        for task in tasks.iter().take(100) {
            let properties = match task_properties(task, self.zone) {
                Ok(properties) => properties,
                Err(error) => {
                    tracing::error!(%error, task_id = %task.id, "failed to map starter task");
                    continue;
                }
            };
            let document = NewMarkdownTextDocument {
                metadata: NewDocumentMetadata::builder(
                    task.configuration.title.as_deref().unwrap_or_default(),
                )
                .id(task.id)
                .build(),
                markdown: task.configuration.description_markdown.clone(),
                subtype: MarkdownSubtype::Task {
                    property_values: Some(properties),
                    pinned_property_definition_ids: Some(
                        task.configuration
                            .property_ids
                            .iter()
                            .map(ToString::to_string)
                            .collect(),
                    ),
                    share_with_team: task.configuration.share_with_team.unwrap_or(false),
                    team_id: None,
                },
            };
            match self
                .documents
                .creator
                .create_task_replay_safe(self.principal, document)
                .await
            {
                Ok(_) => created.push(task.id),
                Err(error) => {
                    tracing::error!(%error, task_id = %task.id, "failed to create starter task")
                }
            }
        }
        Ok(created)
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ApplyError {
    #[error(transparent)]
    Template(#[from] project_templates_core::Error),
    #[error(transparent)]
    Application(#[from] application::Error),
}

pub async fn apply(
    pool: sqlx::PgPool,
    repository: &PgProjectApplications,
    whole_days: &dyn WholeDayDates,
    initiative: &InitiativeServiceType,
    documents: &DocumentsState,
    principal: &CreationPrincipal,
    request: ApplyRequest,
) -> Result<ApplyResponse, ApplyError> {
    let user = principal
        .user()
        .ok_or(project_templates_core::Error::Forbidden)?;
    let zone: Tz = request
        .time_zone
        .parse()
        .map_err(|_| application::Error::Invalid)?;
    let configurations = Configurations(pool.clone());
    let entities = ProjectEntities {
        initiative,
        documents,
        principal,
        zone,
    };
    let attribution = Attribution::from(principal);
    let application = application::Service::new(repository, &configurations, &entities);
    match application
        .resume(user.as_ref(), request.clone(), &attribution)
        .await
    {
        Ok(result) => Ok(result),
        Err(application::Error::NotAdmitted) => {
            let template = service(pool)
                .get(user.as_ref(), request.template_id)
                .await?;
            let calendar_days = whole_days.enabled_for(user).await;
            Ok(application
                .apply(
                    user.as_ref(),
                    &template,
                    request,
                    calendar_days,
                    &attribution,
                )
                .await?)
        }
        Err(error) => Err(error.into()),
    }
}

/// Owning-service reads for the capture use case.
pub struct CaptureSource<'a> {
    pub initiative: &'a InitiativeServiceType,
    pub documents: &'a DocumentsState,
    pub properties: &'a crate::api::context::PropertiesService,
    pub access: &'a crate::api::context::EntityAccessService,
}

impl project_templates_core::capture::Source for CaptureSource<'_> {
    async fn project(
        &self,
        receipt: entity_access_core::models::EntityAccessReceipt<
            entity_access_core::models::ViewAccessLevel,
        >,
    ) -> Result<project_templates_core::capture::CapturedProject, project_templates_core::Error>
    {
        use project_core::ports::InitiativeService;
        use properties_core::PropertiesService;
        let detail = self
            .initiative
            .get(receipt.clone())
            .await
            .map_err(capture_error)?;
        let markdown = self
            .initiative
            .read_description(receipt.clone())
            .await
            .map_err(capture_error)?;
        let mut properties = self
            .properties
            .get_bulk_entity_properties(&[receipt], Vec::new())
            .await
            .map_err(capture_error)?;
        Ok(project_templates_core::capture::CapturedProject {
            title: detail.name,
            markdown,
            properties: captured_properties(
                properties
                    .remove(&properties_core::model::PropertyTargetKey {
                        entity_id: detail.id.to_string(),
                        entity_type: entity_access_core::models::EntityType::Initiative,
                    })
                    .unwrap_or_default(),
            ),
            task_ids: detail.task_ids,
        })
    }

    #[tracing::instrument(
        name = "project_template.capture.read_task_properties",
        skip_all,
        fields(task_count = ids.len()),
        err
    )]
    async fn task_properties(
        &self,
        receipt: &entity_access_core::models::EntityAccessReceipt<
            entity_access_core::models::ViewAccessLevel,
        >,
        ids: &[String],
    ) -> Result<
        std::collections::HashMap<String, Vec<project_templates_core::capture::CapturedProperty>>,
        project_templates_core::Error,
    > {
        use properties_core::PropertiesService;
        let receipts: Vec<_> = self
            .task_receipts(receipt, ids)
            .await?
            .into_values()
            .collect();
        let mut result = std::collections::HashMap::new();
        for chunk in receipts.chunks(100) {
            let rows = self
                .properties
                .get_bulk_entity_properties(chunk, Vec::new())
                .await
                .map_err(capture_error)?;
            for (key, values) in rows {
                result.insert(key.entity_id, captured_properties(values));
            }
        }
        Ok(result)
    }

    #[tracing::instrument(
        name = "project_template.capture.read_tasks",
        skip_all,
        fields(task_count = ids.len()),
        err
    )]
    async fn tasks(
        &self,
        receipt: &entity_access_core::models::EntityAccessReceipt<
            entity_access_core::models::ViewAccessLevel,
        >,
        ids: &[String],
    ) -> Result<
        std::collections::HashMap<String, project_templates_core::capture::CapturedTask>,
        project_templates_core::Error,
    > {
        use futures::{StreamExt, TryStreamExt};
        let receipts = self.task_receipts(receipt, ids).await?;

        // Each body is a separate editing-worker request: read several at
        // once rather than paying every round trip in turn.
        futures::stream::iter(receipts)
            .map(|(id, access)| async move { Ok((id, self.task(access).await?)) })
            .buffer_unordered(CAPTURE_READ_CONCURRENCY)
            .try_collect()
            .await
    }
}

/// Editing-worker reads one capture keeps in flight.
const CAPTURE_READ_CONCURRENCY: usize = 8;

impl CaptureSource<'_> {
    /// View receipts for every task, from one access query. The project only
    /// lists tasks its viewer can see, so a missing receipt means the task was
    /// deleted or its access changed during capture: refuse the capture rather
    /// than drop the task.
    async fn task_receipts(
        &self,
        receipt: &entity_access_core::models::EntityAccessReceipt<
            entity_access_core::models::ViewAccessLevel,
        >,
        ids: &[String],
    ) -> Result<
        std::collections::HashMap<
            String,
            entity_access_core::models::EntityAccessReceipt<
                entity_access_core::models::ViewAccessLevel,
            >,
        >,
        project_templates_core::Error,
    > {
        use entity_access_core::ports::EntityAccessService;
        let user = match receipt.auth() {
            entity_access_core::models::EntityAccessAuth::Authenticated(user) => user,
            _ => return Err(project_templates_core::Error::Forbidden),
        };
        let receipts = self
            .access
            .generate_document_view_access_receipts(user, ids)
            .await
            .map_err(capture_error)?;
        let hidden_task_count = ids.iter().filter(|id| !receipts.contains_key(*id)).count();
        if hidden_task_count > 0 {
            tracing::warn!(
                hidden_task_count,
                "capture lists tasks the viewer cannot see or that no longer exist"
            );
            return Err(project_templates_core::Error::Forbidden);
        }
        Ok(receipts)
    }

    /// Read one visible task's title and Markdown.
    async fn task(
        &self,
        access: entity_access_core::models::EntityAccessReceipt<
            entity_access_core::models::ViewAccessLevel,
        >,
    ) -> Result<project_templates_core::capture::CapturedTask, project_templates_core::Error> {
        use documents_core::ports::DocumentService;
        let response = self
            .documents
            .service
            .get_document(access.clone())
            .await
            .map_err(capture_error)?;
        let metadata = response.document_metadata.metadata;
        let document = shared_types::document::DocumentBasic {
            document_id: metadata.document_id,
            document_name: metadata.document_name.clone(),
            owner: metadata.owner,
            file_type: metadata.file_type,
            sub_type: metadata.sub_type,
            branched_from_id: metadata.branched_from_id,
            branched_from_version_id: metadata.branched_from_version_id,
            document_family_id: metadata.document_family_id,
            project_id: metadata.project_id,
            deleted_at: metadata.deleted_at,
        };
        let markdown = documents_core::markdown_body::read_markdown(
            self.documents.editing_worker.as_ref(),
            &self.documents.document_permission_jwt_secret,
            access,
            &document,
        )
        .await
        .map_err(capture_error)?
        .markdown;
        Ok(project_templates_core::capture::CapturedTask {
            title: document.document_name,
            markdown,
        })
    }
}

fn captured_properties(
    values: Vec<
        properties_types::service::entity_property_with_definition::EntityPropertyWithDefinition,
    >,
) -> Vec<project_templates_core::capture::CapturedProperty> {
    values
        .into_iter()
        .map(
            |property| project_templates_core::capture::CapturedProperty {
                id: property.definition.id,
                multi: property.definition.is_multi_select,
                metadata: property.definition.is_metadata,
                data_type: property.definition.data_type,
                status_completed: property.has_selected_group(StatusCategory::Completed.as_group()),
                owner: property.definition.owner,
                value: property.value,
            },
        )
        .collect()
}

fn capture_error(
    error: impl std::error::Error + Send + Sync + 'static,
) -> project_templates_core::Error {
    project_templates_core::Error::Internal(rootcause::Report::new(error).into_dynamic())
}
