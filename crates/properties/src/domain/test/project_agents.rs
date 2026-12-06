//! A task created in or moved into a project takes the project's Agent when
//! it has none of its own.

use super::agent_field::FakeEligibility;
use super::*;
use crate::domain::error::InvalidStoredPropertyValue;
use crate::domain::ports::AgentEligibilityVerdict;
use models_properties::EntityReference;

const PROJECT: &str = "0e1e0000-0000-4000-8000-000000000001";

fn agent() -> EntityReference {
    EntityReference::new(
        bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
        EntityType::User,
    )
}

fn project_agent() -> Option<PropertyValue> {
    Some(PropertyValue::EntityRef(vec![agent()]))
}

fn task_repo(task_id: Uuid) -> MockPropertiesRepo {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_document_sub_types()
        .withf(move |ids| ids == [task_id])
        .returning(move |_| {
            Box::pin(async move { Ok(HashMap::from([(task_id, DocumentSubType::Task)])) })
        });
    repo
}

/// A repository whose project holds `project_value` as its Agent.
fn project_repo(task_id: Uuid, project_value: Option<PropertyValue>) -> MockPropertiesRepo {
    let mut repo = task_repo(task_id);
    repo.expect_get_entity_property_value()
        .withf(|id, kind, property| {
            id == PROJECT
                && *kind == EntityType::Initiative
                && *property == SystemPropertyKey::AGENT_UUID
        })
        .return_once(|_, _, _| Box::pin(async move { Ok(project_value) }));
    repo
}

fn inheriting_service(
    repo: MockPropertiesRepo,
    verdict: AgentEligibilityVerdict,
) -> (
    PropertiesServiceImpl<
        MockPropertiesRepo,
        MockPermissionService,
        MockNotificationService,
        RecordingEventBroker,
    >,
    RecordingEventBroker,
    Arc<FakeEligibility>,
) {
    let events = RecordingEventBroker::default();
    let eligibility = FakeEligibility::answering(verdict);
    let service =
        service_with_event_broker(repo, events.clone()).with_agent_eligibility(eligibility.clone());
    (service, events, eligibility)
}

#[tokio::test]
async fn inheritance_classifies_invalid_values_without_hiding_repository_failures() {
    for source_read_fails in [false, true] {
        for invalid_value in [false, true] {
            let task_id = Uuid::from_u128(1);
            let mut repo = task_repo(task_id);
            let error = if invalid_value {
                anyhow::Error::new(InvalidStoredPropertyValue)
            } else {
                anyhow::Error::new(std::io::Error::other("database unavailable"))
            }
            .context("property repository operation failed");
            if source_read_fails {
                repo.expect_get_entity_property_value()
                    .once()
                    .return_once(|_, _, _| Box::pin(async move { Err(error) }));
            } else {
                repo.expect_get_entity_property_value()
                    .once()
                    .return_once(|_, _, _| Box::pin(async { Ok(project_agent()) }));
                repo.expect_set_entity_property_if_empty()
                    .once()
                    .return_once(|_, _, _, _| Box::pin(async move { Err(error) }));
            }
            let (service, events, _) = inheriting_service(repo, AgentEligibilityVerdict::Eligible);
            let result = service
                .inherit_project_agent(
                    &view_receipt(PROJECT, EntityType::Initiative),
                    &edit_receipt(&task_id.to_string(), EntityType::Task),
                )
                .await;
            if invalid_value {
                assert!(matches!(result, Err(PropertiesErr::Validation(_))));
            } else {
                assert!(
                    matches!(result, Err(PropertiesErr::Repo(error)) if error.is::<std::io::Error>())
                );
            }
            assert!(events.events().is_empty());
        }
    }
}

#[tokio::test]
async fn a_task_without_an_agent_takes_the_projects_with_an_attributed_event() {
    let task_id = Uuid::from_u128(1);
    let mut repo = project_repo(task_id, project_agent());
    repo.expect_set_entity_property_if_empty()
        .withf(move |id, kind, property, value| {
            id == task_id.to_string()
                && *kind == EntityType::Task
                && *property == SystemPropertyKey::AGENT_UUID
                && Some(value.clone()) == project_agent()
        })
        .return_once(|id, kind, property, value| {
            let snapshot = entity_property_mutation(id, kind, property, Some(value));
            Box::pin(async move { Ok(Some(snapshot)) })
        });
    let (service, events, eligibility) =
        inheriting_service(repo, AgentEligibilityVerdict::Eligible);

    service
        .inherit_project_agent(
            &view_receipt(PROJECT, EntityType::Initiative),
            &edit_receipt(&task_id.to_string(), EntityType::Task),
        )
        .await
        .unwrap();

    // Judged as the person who moved the task.
    assert_eq!(
        eligibility.asked(),
        [(Some(caller_user_id().to_string()), bot_id::CODEX_BOT_ID)]
    );
    let event = only_published_property_event(&events);
    let metadata = &event.envelope["metadata"];
    assert_eq!(metadata["actor_user_id"], caller_user_id().as_ref());
    assert_eq!(
        metadata["property_definition_id"],
        SystemPropertyKey::AGENT_UUID.to_string()
    );
    assert_eq!(
        metadata["value"],
        serde_json::to_value(project_agent()).unwrap()
    );
    assert_eq!(metadata["inherited_from_project"], PROJECT);
}

#[tokio::test]
async fn a_task_that_has_an_agent_keeps_it() {
    let task_id = Uuid::from_u128(1);
    let mut repo = project_repo(task_id, project_agent());
    repo.expect_set_entity_property_if_empty()
        .return_once(|_, _, _, _| Box::pin(async { Ok(None) }));
    let (service, events, _) = inheriting_service(repo, AgentEligibilityVerdict::Eligible);

    service
        .inherit_project_agent(
            &view_receipt(PROJECT, EntityType::Initiative),
            &edit_receipt(&task_id.to_string(), EntityType::Task),
        )
        .await
        .unwrap();

    assert!(events.events().is_empty());
}

#[tokio::test]
async fn an_agent_the_mover_may_not_use_is_not_inherited() {
    for verdict in [
        AgentEligibilityVerdict::NotYours,
        AgentEligibilityVerdict::Unavailable,
        AgentEligibilityVerdict::NotAnAgent,
    ] {
        let task_id = Uuid::from_u128(1);
        let mut repo = project_repo(task_id, project_agent());
        repo.expect_set_entity_property_if_empty().times(0);
        let (service, events, _) = inheriting_service(repo, verdict);

        let result = service
            .inherit_project_agent(
                &view_receipt(PROJECT, EntityType::Initiative),
                &edit_receipt(&task_id.to_string(), EntityType::Task),
            )
            .await;

        assert!(
            matches!(result, Err(PropertiesErr::Validation(_))),
            "{verdict:?}"
        );
        assert!(events.events().is_empty());
    }
}

#[tokio::test]
async fn inheritance_preserves_a_delegated_bot_actor() {
    let task_id = Uuid::from_u128(1);
    let mut repo = project_repo(task_id, project_agent());
    repo.expect_set_entity_property_if_empty()
        .return_once(|id, kind, property, value| {
            let snapshot = entity_property_mutation(id, kind, property, Some(value));
            Box::pin(async move { Ok(Some(snapshot)) })
        });
    let bot_id = bot_id::MACRO_SYSTEM_BOT_ID;
    let scope = BotReceiptScope::User {
        acting_user: caller_user_id(),
    };
    let project = ViewReceipt::dangerously_assert_bot(
        bot_id.into_storage_id(),
        scope.clone(),
        PROJECT,
        AccessEntityType::Initiative,
    );
    let task = EditReceipt::dangerously_assert_bot(
        bot_id.into_storage_id(),
        scope,
        &task_id.to_string(),
        AccessEntityType::Document,
    );
    let (service, events, eligibility) =
        inheriting_service(repo, AgentEligibilityVerdict::Eligible);
    service
        .inherit_project_agent(&project, &task)
        .await
        .unwrap();

    // A task an agent creates in the project takes its agent too, judged as
    // the person the agent acts for.
    assert_eq!(
        eligibility.asked(),
        [(Some(caller_user_id().to_string()), bot_id::CODEX_BOT_ID)]
    );
    let event = only_published_property_event(&events);
    assert_eq!(
        event.envelope["metadata"]["actor"],
        bot_id.into_storage_id().as_ref(),
    );
    assert_eq!(
        event.envelope["metadata"]["on_behalf_of"],
        caller_user_id().as_ref(),
    );
    assert!(event.envelope["metadata"]["actor_user_id"].is_null());
}

#[tokio::test]
async fn projects_without_an_agent_do_not_change_tasks() {
    for value in [None, Some(PropertyValue::EntityRef(vec![]))] {
        let task_id = Uuid::from_u128(1);
        let mut repo = project_repo(task_id, value);
        repo.expect_set_entity_property_if_empty().times(0);
        let (service, events, eligibility) =
            inheriting_service(repo, AgentEligibilityVerdict::Eligible);
        service
            .inherit_project_agent(
                &view_receipt(PROJECT, EntityType::Initiative),
                &edit_receipt(&task_id.to_string(), EntityType::Task),
            )
            .await
            .unwrap();
        assert!(events.events().is_empty());
        assert!(eligibility.asked().is_empty());
    }
}

#[tokio::test]
async fn inheritance_rejects_mismatched_actors_before_reading_or_writing() {
    let service =
        service_with_event_broker(MockPropertiesRepo::new(), RecordingEventBroker::default());
    let result = service
        .inherit_project_agent(
            &view_receipt(PROJECT, EntityType::Initiative),
            &edit_receipt_for_user(
                "macro|other@example.com",
                &Uuid::from_u128(1).to_string(),
                EntityType::Task,
            ),
        )
        .await;
    assert!(matches!(result, Err(PropertiesErr::PermissionDenied)));
}

#[tokio::test]
async fn inheritance_ignores_documents_that_are_no_longer_tasks() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_document_sub_types()
        .return_once(|_| Box::pin(async { Ok(HashMap::new()) }));
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    service
        .inherit_project_agent(
            &view_receipt(PROJECT, EntityType::Initiative),
            &edit_receipt(&Uuid::from_u128(1).to_string(), EntityType::Document),
        )
        .await
        .unwrap();
}
