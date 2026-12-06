//! Compose project templates with the primary-backed Teams membership.

use activity::Attribution;
use chrono_tz::Tz;
use documents_hex::domain::{
    create::{MarkdownSubtype, NewDocumentMetadata, NewMarkdownTextDocument},
    models::PropertyInput,
};
use initiative::domain::models::InitiativeId;
use model_owner::CreationPrincipal;
use models_permissions::share_permission::InitialLinkShare;
use models_properties::{EntityReference, EntityType, api::SetPropertyValue};
use project_templates::{
    application::{
        self, ApplyRequest, ApplyResponse, Entities, PreparedProject, PreparedTask,
        TaskConfigurations,
    },
    domain::Service,
    outbound::{PgProjectTemplates, application::PgProjectApplications},
};
use properties::domain::ports::WholeDayDates;
use system_properties::SystemPropertyKey;
use task_templates::domain::TaskTemplateConfiguration;
use uuid::Uuid;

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
    type Err = task_templates::domain::Error;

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
            Err(task_templates::domain::Error::NotFound) => Ok(None),
            Err(error) => Err(error),
        }
    }
}

/// The bots domain's answer to which agents the applier may put to work.
struct ApplierAgents(
    bots::outbound::agent_eligibility::BotRepoAgentEligibility<
        bots::outbound::pg_bots_repo::PgBotsRepo,
    >,
);

impl application::Agents for ApplierAgents {
    type Err = std::io::Error;

    async fn usable(
        &self,
        user: &str,
        agent: &bot_id::BotIdStr<'static>,
    ) -> Result<bool, Self::Err> {
        use macro_user_id::cowlike::CowLike;
        use properties::{AgentEligibility, AgentEligibilityVerdict};
        let setter = macro_user_id::user_id::MacroUserIdStr::parse_from_str(user)
            .map_err(|error| std::io::Error::other(error.to_string()))?
            .into_owned();
        let verdict = self
            .0
            .eligibility(Some(&setter), agent.bot_id())
            .await
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        Ok(verdict == AgentEligibilityVerdict::Eligible)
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
                SystemPropertyKey::AGENT_UUID,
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
    // The task's own agent goes before its project, so joining the project
    // keeps it rather than giving it the project's agent.
    if let Some(agent) = &task.agent {
        values.push(PropertyInput {
            property_id: SystemPropertyKey::AGENT_UUID.to_string(),
            value: application::agent_value(agent),
        });
    }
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
        project_templates::domain::StarterAssignee::Person { user_id } => vec![EntityReference {
            entity_id: user_id.clone(),
            entity_type: EntityType::User,
            specific_message_id: None,
        }],
        project_templates::domain::StarterAssignee::Unassigned => Vec::new(),
        project_templates::domain::StarterAssignee::Lead => {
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
    Template(#[from] project_templates::domain::Error),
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
        .ok_or(project_templates::domain::Error::Forbidden)?;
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
    let agents = ApplierAgents(
        bots::outbound::agent_eligibility::BotRepoAgentEligibility::new(
            bots::outbound::pg_bots_repo::PgBotsRepo::new(pool.clone()),
        ),
    );
    let application = application::Service::new(repository, &configurations, &entities, &agents);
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

impl project_templates::capture::Source for CaptureSource<'_> {
    async fn project(
        &self,
        receipt: entity_access::domain::models::EntityAccessReceipt<
            entity_access::domain::models::ViewAccessLevel,
        >,
    ) -> Result<project_templates::capture::CapturedProject, project_templates::domain::Error> {
        use initiative::domain::ports::InitiativeService;
        use properties::PropertiesService;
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
        Ok(project_templates::capture::CapturedProject {
            title: detail.name,
            markdown,
            properties: captured_properties(
                properties
                    .remove(&properties::domain::model::PropertyTargetKey {
                        entity_id: detail.id.to_string(),
                        entity_type: entity_access::domain::models::EntityType::Initiative,
                    })
                    .unwrap_or_default(),
            ),
            task_ids: detail.task_ids,
        })
    }

    async fn task_properties(
        &self,
        receipt: &entity_access::domain::models::EntityAccessReceipt<
            entity_access::domain::models::ViewAccessLevel,
        >,
        ids: &[String],
    ) -> Result<
        std::collections::HashMap<String, Vec<project_templates::capture::CapturedProperty>>,
        project_templates::domain::Error,
    > {
        use entity_access::domain::ports::EntityAccessService;
        use properties::PropertiesService;
        let user = match receipt.auth() {
            entity_access::domain::models::EntityAccessAuth::Authenticated(user) => user,
            _ => return Err(project_templates::domain::Error::Forbidden),
        };
        let mut result = std::collections::HashMap::new();
        for chunk in ids.chunks(100) {
            let mut receipts = Vec::with_capacity(chunk.len());
            for id in chunk {
                let task = self.access.generate_entity_access_receipt::<entity_access::domain::models::ViewAccessLevel>(user, None, id, entity_access::domain::models::EntityType::Document).await.map_err(capture_error)?;
                receipts.push(task);
            }
            let rows = self
                .properties
                .get_bulk_entity_properties(&receipts, Vec::new())
                .await
                .map_err(capture_error)?;
            for (key, values) in rows {
                result.insert(key.entity_id, captured_properties(values));
            }
        }
        Ok(result)
    }

    async fn task(
        &self,
        receipt: &entity_access::domain::models::EntityAccessReceipt<
            entity_access::domain::models::ViewAccessLevel,
        >,
        id: &str,
    ) -> Result<project_templates::capture::CapturedTask, project_templates::domain::Error> {
        use documents_hex::domain::ports::DocumentService;
        use entity_access::domain::ports::EntityAccessService;
        let user = match receipt.auth() {
            entity_access::domain::models::EntityAccessAuth::Authenticated(user) => user,
            _ => return Err(project_templates::domain::Error::Forbidden),
        };
        let access = self
            .access
            .generate_entity_access_receipt::<entity_access::domain::models::ViewAccessLevel>(
                user,
                None,
                id,
                entity_access::domain::models::EntityType::Document,
            )
            .await
            .map_err(capture_error)?;
        let response = self
            .documents
            .service
            .get_document(access.clone())
            .await
            .map_err(capture_error)?;
        let metadata = response.document_metadata.metadata;
        let document = model::document::DocumentBasic {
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
        let markdown = documents_hex::domain::markdown_body::read_markdown(
            self.documents.editing_worker.as_ref(),
            &self.documents.document_permission_jwt_secret,
            access,
            &document,
        )
        .await
        .map_err(capture_error)?
        .markdown;
        Ok(project_templates::capture::CapturedTask {
            title: document.document_name,
            markdown,
        })
    }
}

fn captured_properties(
    values: Vec<
        models_properties::service::entity_property_with_definition::EntityPropertyWithDefinition,
    >,
) -> Vec<project_templates::capture::CapturedProperty> {
    values
        .into_iter()
        .map(|property| project_templates::capture::CapturedProperty {
            id: property.definition.id,
            multi: property.definition.is_multi_select,
            metadata: property.definition.is_metadata,
            data_type: property.definition.data_type,
            owner: property.definition.owner,
            value: property.value,
        })
        .collect()
}

fn capture_error(
    error: impl std::error::Error + Send + Sync + 'static,
) -> project_templates::domain::Error {
    project_templates::domain::Error::Internal(rootcause::Report::new(error).into_dynamic())
}
