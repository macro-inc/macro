//! Starter document seeding invoked by `Cleanup/InitializeStarterDocs`.

use entity_kind::EntityType;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;
use properties_types::api::{AddPropertyOptionRequest, AddStringOptionRequest, SetPropertyValue};
use properties_types::service::property_option::PropertyOptionValue;
use {channels_core::models::CreateEntityMentionOptions, channels_core::ports::ChannelService};
use {
    documents_core::create::MarkdownSubtype, documents_core::create::NewDocumentMetadata,
    documents_core::create::NewMarkdownTextDocument, documents_core::models::DocumentError,
    documents_core::models::PropertyInput, documents_core::starter::seed_starter_documents,
};
use {
    entity_access_core::models::BotAccessScope, entity_access_core::models::EditAccessLevel,
    entity_access_core::ports::EntityAccessService,
};
use {favorites_core::ports::FavoriteView, favorites_core::ports::FavoritesService};
use {properties_core::PropertiesService as _, properties_core::model::TagScope};
use {
    system_properties_core::model::PriorityOption, system_properties_core::model::StatusOption,
    system_properties_core::model::SystemPropertyKey,
};

use crate::api::context::ApiContext;

#[cfg(test)]
mod test;

pub(crate) const HOW_TO_GUIDE_NAME: &str = "Macro how to guide";
const HOW_TO_GUIDE_TEMPLATE: &str = include_str!("../api/documents/template/macro_how_to_guide.md");

struct StarterTask {
    name: &'static str,
    template: &'static str,
    id_placeholder: &'static str,
    name_placeholder: &'static str,
    priority: PriorityOption,
}

const STARTER_TASKS: [StarterTask; 3] = [
    StarterTask {
        name: "Intro to tasks",
        template: include_str!("../api/documents/template/learn_about_tasks.md"),
        id_placeholder: "LEARN_ABOUT_TASKS_ID",
        name_placeholder: "LEARN_ABOUT_TASKS_NAME",
        priority: PriorityOption::High,
    },
    StarterTask {
        name: "Advanced task features",
        template: include_str!("../api/documents/template/advanced_task_features.md"),
        id_placeholder: "ADVANCED_TASK_FEATURES_ID",
        name_placeholder: "ADVANCED_TASK_FEATURES_NAME",
        priority: PriorityOption::Medium,
    },
    StarterTask {
        name: "How we use tasks at Macro",
        template: include_str!("../api/documents/template/how_we_use_tasks.md"),
        id_placeholder: "HOW_WE_USE_TASKS_ID",
        name_placeholder: "HOW_WE_USE_TASKS_NAME",
        priority: PriorityOption::Low,
    },
];

const STARTER_DOCS_INITIALIZED_MESSAGE_TYPE: &str = "starter_docs_initialized";
const DOCS_TAG_LABEL: &str = "docs";
const DOCS_TAG_COLOR: &str = "#0091FF";

/// The id of one of a signup's starter documents: UUIDv5 over the document
/// name in the namespace of the signup's random `id_seed`. Every retry passes
/// the same seed and computes the same id, so the primary key dedupes creation
/// instead of seeding duplicates.
///
/// Never derive an id from the user: anyone who knows the user could then
/// work it out. Ids once did (see the SQL function
/// `document_id_is_guessable`), and those documents grant no link access.
fn starter_doc_id(id_seed: &uuid::Uuid, document_name: &str) -> uuid::Uuid {
    uuid::Uuid::new_v5(id_seed, document_name.as_bytes())
}

async fn resolve_docs_tag(
    state: &ApiContext,
    user_id: &MacroUserIdStr<'_>,
) -> Option<(uuid::Uuid, uuid::Uuid)> {
    let tag_set = state
        .properties_service
        .ensure_tag_set(user_id, None, TagScope::User)
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to provision personal tag set"))
        .ok()?;
    let Some(definition_id) = tag_set.definition.as_ref().map(|definition| definition.id) else {
        tracing::error!("provisioned personal tag set has no definition");
        return None;
    };

    if let Some(existing) = tag_set.options.iter().find(|option| {
        matches!(&option.value, PropertyOptionValue::String(label) if label == DOCS_TAG_LABEL)
    }) {
        return Some((definition_id, existing.id));
    }

    state
        .properties_service
        .get_or_create_property_option(
            user_id,
            None,
            definition_id,
            &AddPropertyOptionRequest::SelectString {
                option: AddStringOptionRequest {
                    display_order: tag_set.options.len() as i32,
                    value: DOCS_TAG_LABEL.to_string(),
                    color: Some(DOCS_TAG_COLOR.to_string()),
                },
            },
        )
        .await
        .inspect_err(|e| tracing::error!(error=?e, "failed to create personal docs tag"))
        .ok()
        .map(|option| (definition_id, option.id))
}

#[derive(Debug, thiserror::Error)]
#[error("starter document initialization incomplete")]
pub(crate) struct IncompleteStarterDocs;

/// Initialize starter docs for `user_id`, loading their `organization_id` from
/// MacroDB so bot/favorite access receipts preserve exact organization parity.
/// Their ids derive from `id_seed` ([`starter_doc_id`]).
#[tracing::instrument(skip_all)]
pub(crate) async fn initialize_for_user(
    state: &ApiContext,
    user_id: &MacroUserIdStr<'_>,
    id_seed: uuid::Uuid,
) -> Result<uuid::Uuid, IncompleteStarterDocs> {
    tracing::info!("initialize starter docs");

    let organization_id = macro_db_client::user::get::get_user_organization::get_user_organization(
        &state.db,
        user_id.as_ref(),
    )
    .await
    .inspect_err(|error| tracing::error!(?error, "failed to load starter docs user organization"))
    .map_err(|_| IncompleteStarterDocs)?
    .map(i64::from);

    let system_for_user = &CreationPrincipal::BotForUser {
        bot: bot_id::MACRO_SYSTEM_BOT_ID,
        user: user_id.clone().into_owned(),
    };

    let task_ids: Vec<String> = STARTER_TASKS
        .iter()
        .map(|task| starter_doc_id(&id_seed, task.name).to_string())
        .collect();
    let guide_id = starter_doc_id(&id_seed, HOW_TO_GUIDE_NAME).to_string();

    let docs_tag = resolve_docs_tag(state, user_id).await;
    let mut incomplete = docs_tag.is_none();
    let fill = |template: &str| {
        let mut filled = template.to_string();
        if let Some((tag_definition_id, tag_option_id)) = docs_tag {
            filled = filled
                .replace("DOCS_TAG_OPTION_ID", &tag_option_id.to_string())
                .replace("DOCS_TAG_DEFINITION_ID", &tag_definition_id.to_string())
                .replace("DOCS_TAG_LABEL", DOCS_TAG_LABEL)
                .replace("DOCS_TAG_COLOR", DOCS_TAG_COLOR);
        }
        for (task, id) in STARTER_TASKS.iter().zip(&task_ids) {
            filled = filled
                .replace(task.id_placeholder, id)
                .replace(task.name_placeholder, task.name);
        }
        filled
    };

    let state_ref = state;
    let tag_document = |id: uuid::Uuid| async move {
        let state = state_ref;
        let document_id = id.to_string();
        let Some((tag_definition_id, tag_option_id)) = docs_tag else {
            return Err(DocumentError::Internal(anyhow::anyhow!(
                "failed to resolve starter doc tag"
            )));
        };
        let receipt = state
            .entity_access_service
            .generate_bot_entity_access_receipt::<EditAccessLevel>(
                bot_id::MACRO_SYSTEM_BOT_ID,
                BotAccessScope::User {
                    user_id: user_id.clone().into_owned(),
                    user_org_id: organization_id,
                },
                &document_id,
                EntityType::Document,
            )
            .await
            .map_err(|e| {
                tracing::error!(error=?e, document_id, "failed to authorize starter doc tag");
                DocumentError::Internal(anyhow::anyhow!(e))
            })?;
        state
            .properties_service
            .add_entity_property_option(&receipt, tag_definition_id, tag_option_id)
            .await
            .map_err(|e| {
                tracing::error!(error=?e, document_id, "failed to tag starter doc");
                DocumentError::Internal(anyhow::anyhow!(e))
            })
    };

    let mut documents: Vec<_> = STARTER_TASKS
        .iter()
        .map(|task| {
            let id = starter_doc_id(&id_seed, task.name);
            (
                id,
                NewMarkdownTextDocument {
                    metadata: NewDocumentMetadata::builder(task.name).id(id).build(),
                    markdown: fill(task.template),
                    subtype: MarkdownSubtype::Task {
                        pinned_property_definition_ids: None,
                        property_values: Some(vec![
                            PropertyInput {
                                property_id: SystemPropertyKey::ASSIGNEES_UUID.to_string(),
                                value: SetPropertyValue::MultiEntityReference {
                                    references: vec![properties_types::EntityReference {
                                        entity_id: user_id.as_ref().to_string(),
                                        entity_type: properties_types::EntityType::User,
                                        specific_message_id: None,
                                    }],
                                },
                            },
                            PropertyInput {
                                property_id: SystemPropertyKey::STATUS_UUID.to_string(),
                                value: SetPropertyValue::SelectOption {
                                    option_id: StatusOption::NotStarted.uuid(),
                                },
                            },
                            PropertyInput {
                                property_id: SystemPropertyKey::PRIORITY_UUID.to_string(),
                                value: SetPropertyValue::SelectOption {
                                    option_id: task.priority.uuid(),
                                },
                            },
                        ]),
                        share_with_team: false,
                        team_id: None,
                    },
                },
            )
        })
        .collect();
    let guide_uuid = starter_doc_id(&id_seed, HOW_TO_GUIDE_NAME);
    if docs_tag.is_some() {
        documents.push((
            guide_uuid,
            NewMarkdownTextDocument {
                metadata: NewDocumentMetadata::builder(HOW_TO_GUIDE_NAME)
                    .id(guide_uuid)
                    .build(),
                markdown: fill(HOW_TO_GUIDE_TEMPLATE),
                subtype: MarkdownSubtype::Note,
            },
        ));
    }
    let seeded = seed_starter_documents(
        documents,
        |document| async move {
            state_ref
                .documents_state
                .creator
                .create_markdown_text(system_for_user, document)
                .await
                .map(|_| ())
        },
        tag_document,
    )
    .await;
    incomplete |= seeded.incomplete;
    let guide_available = seeded.available.contains(&guide_uuid);
    let created_now: std::collections::HashSet<_> = seeded
        .created
        .into_iter()
        .map(|id| id.to_string())
        .collect();

    let mut mention_pairs: Vec<(String, String)> = Vec::new();
    for (target, target_id) in STARTER_TASKS.iter().zip(&task_ids) {
        if HOW_TO_GUIDE_TEMPLATE.contains(target.id_placeholder) && created_now.contains(&guide_id)
        {
            mention_pairs.push((guide_id.clone(), target_id.clone()));
        }
        for (source, source_id) in STARTER_TASKS.iter().zip(&task_ids) {
            if source_id != target_id
                && source.template.contains(target.id_placeholder)
                && created_now.contains(source_id)
            {
                mention_pairs.push((source_id.clone(), target_id.clone()));
            }
        }
    }
    for (source_id, target_id) in mention_pairs {
        let _ = state
            .channel_service
            .create_entity_mention(CreateEntityMentionOptions {
                id: None,
                source_entity_type: "document".to_string(),
                source_entity_id: source_id.clone(),
                entity_type: "document".to_string(),
                entity_id: target_id.to_string(),
                user_id: Some(user_id.as_ref().to_string()),
            })
            .await
            .inspect_err(|e| {
                tracing::error!(
                    error=?e,
                    source_id=%source_id,
                    target_id=%target_id,
                    "failed to record starter doc mention backlink"
                );
            });
    }

    if guide_available {
        let favorite_result = async {
            let how_to_guide_receipt = state
                .entity_access_service
                .generate_entity_access_receipt::<FavoriteView>(
                    user_id,
                    organization_id,
                    &guide_id,
                    EntityType::Document,
                )
                .await
                .map_err(|e| {
                    tracing::error!(error=?e, "failed to authorize how to guide document favorite");
                    IncompleteStarterDocs
                })?;

            state
                .favorites_service
                .add_favorite(&how_to_guide_receipt)
                .await
                .map_err(|e| {
                    tracing::error!(error=?e, "failed to favorite how to guide document");
                    IncompleteStarterDocs
                })?;
            Ok::<(), IncompleteStarterDocs>(())
        }
        .await;
        if favorite_result.is_err() {
            incomplete = true;
        }
    }

    let _ = state
        .conn_gateway_client
        .send_message(
            EntityType::User.with_entity_str(user_id.as_ref()),
            STARTER_DOCS_INITIALIZED_MESSAGE_TYPE.to_string(),
            serde_json::json!({}),
        )
        .await
        .inspect_err(|e| {
            tracing::warn!(error=?e, "failed to push starter docs initialized");
        });

    if incomplete {
        return Err(IncompleteStarterDocs);
    }

    Ok(guide_uuid)
}
