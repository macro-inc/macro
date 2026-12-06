//! The Agent field takes one eligible in-app agent; Assignees takes no agents.

use super::*;
use crate::domain::ports::{AgentEligibility, AgentEligibilityVerdict};
use models_properties::EntityReference;
use models_properties::api::requests::SetPropertyValue;
use std::pin::Pin;

const AGENT: bot_id::BotId =
    bot_id::BotId::new_from_uuid(Uuid::from_u128(0x00ab_cdef_0000_4000_8000_0000_0000_0001));

/// Answers every question with one verdict and records who asked about what.
#[derive(Debug)]
pub(super) struct FakeEligibility {
    verdict: AgentEligibilityVerdict,
    asked: Mutex<Vec<(Option<String>, bot_id::BotId)>>,
}

impl FakeEligibility {
    pub(super) fn answering(verdict: AgentEligibilityVerdict) -> Arc<Self> {
        Arc::new(Self {
            verdict,
            asked: Mutex::default(),
        })
    }

    pub(super) fn asked(&self) -> Vec<(Option<String>, bot_id::BotId)> {
        self.asked.lock().unwrap().clone()
    }
}

impl AgentEligibility for FakeEligibility {
    fn eligibility<'a>(
        &'a self,
        setter: Option<&'a MacroUserIdStr<'static>>,
        agent: bot_id::BotId,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<AgentEligibilityVerdict>> + Send + 'a>> {
        self.asked
            .lock()
            .unwrap()
            .push((setter.map(ToString::to_string), agent));
        Box::pin(std::future::ready(Ok(self.verdict)))
    }
}

fn definition(id: Uuid, is_multi_select: bool) -> PropertyDefinition {
    PropertyDefinition {
        id,
        owner: PropertyOwner::System,
        display_name: SystemPropertyKey::from_uuid(id)
            .map(|key| key.display_name())
            .unwrap_or_default()
            .into(),
        data_type: DataType::Entity,
        is_multi_select,
        specific_entity_type: Some(EntityType::User),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        is_system: true,
        is_metadata: false,
    }
}

fn agent_reference(entity_id: &str) -> SetPropertyValue {
    SetPropertyValue::EntityReference {
        reference: EntityReference::new(entity_id, EntityType::User),
    }
}

fn agent_storage_id() -> String {
    AGENT.into_storage_id().as_ref().to_owned()
}

fn stored_agent() -> PropertyValue {
    PropertyValue::EntityRef(vec![EntityReference::new(
        agent_storage_id(),
        EntityType::User,
    )])
}

/// A repository holding one task, which expects `writes` upserts.
fn task_repo(task_id: Uuid, definition: PropertyDefinition, writes: usize) -> MockPropertiesRepo {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_document_sub_types().returning(move |_| {
        Box::pin(async move { Ok(HashMap::from([(task_id, DocumentSubType::Task)])) })
    });
    repo.expect_get_property_definition().returning(move |_| {
        let definition = definition.clone();
        Box::pin(async move { Ok(Some(definition)) })
    });
    repo.expect_upsert_entity_property()
        .times(writes)
        .returning(|id, kind, property_id, value| {
            let snapshot = entity_property_mutation(id, kind, property_id, value);
            Box::pin(async move { Ok(snapshot) })
        });
    repo
}

fn service(
    repo: MockPropertiesRepo,
    eligibility: Option<Arc<FakeEligibility>>,
) -> PropertiesServiceImpl<
    MockPropertiesRepo,
    MockPermissionService,
    MockNotificationService,
    RecordingEventBroker,
> {
    let service = service_with_event_broker(repo, RecordingEventBroker::default());
    match eligibility {
        Some(eligibility) => service.with_agent_eligibility(eligibility),
        None => service,
    }
}

fn task_receipt(task_id: Uuid) -> EditReceipt {
    edit_receipt(&task_id.to_string(), EntityType::Document)
}

#[tokio::test]
async fn an_eligible_agent_is_stored_on_tasks_and_projects() {
    for on_project in [false, true] {
        let task_id = Uuid::now_v7();
        let eligibility = FakeEligibility::answering(AgentEligibilityVerdict::Eligible);
        let service = service(
            task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 1),
            Some(eligibility.clone()),
        );
        let receipt = if on_project {
            edit_receipt("project", EntityType::Initiative)
        } else {
            task_receipt(task_id)
        };

        let property = service
            .set_entity_property(
                &receipt,
                SystemPropertyKey::AGENT_UUID,
                Some(agent_reference(&agent_storage_id())),
            )
            .await
            .unwrap();

        assert_eq!(property.value, Some(stored_agent()));
        assert_eq!(
            eligibility.asked(),
            [(Some(caller_user_id().to_string()), AGENT)]
        );
    }
}

#[tokio::test]
async fn agents_the_setter_may_not_use_are_refused_without_writing() {
    for verdict in [
        AgentEligibilityVerdict::NotAnAgent,
        AgentEligibilityVerdict::Unavailable,
        AgentEligibilityVerdict::NotYours,
    ] {
        let task_id = Uuid::now_v7();
        let service = service(
            task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 0),
            Some(FakeEligibility::answering(verdict)),
        );

        let result = service
            .set_entity_property(
                &task_receipt(task_id),
                SystemPropertyKey::AGENT_UUID,
                Some(agent_reference(&agent_storage_id())),
            )
            .await;

        assert!(
            matches!(result, Err(PropertiesErr::Validation(_))),
            "{verdict:?}: {result:?}"
        );
    }
}

#[tokio::test]
async fn people_teammates_and_other_shapes_are_not_agents() {
    let two_agents = SetPropertyValue::MultiEntityReference {
        references: vec![
            EntityReference::new(agent_storage_id(), EntityType::User),
            EntityReference::new(
                bot_id::CODEX_BOT_ID.into_storage_id().as_ref(),
                EntityType::User,
            ),
        ],
    };
    for (value, multi) in [
        // A person, or a hosted agent teammate: both are `macro|` users.
        (agent_reference("macro|person@example.com"), false),
        (
            SetPropertyValue::EntityReference {
                reference: EntityReference::new(agent_storage_id(), EntityType::Document),
            },
            false,
        ),
        (two_agents, true),
    ] {
        let task_id = Uuid::now_v7();
        let eligibility = FakeEligibility::answering(AgentEligibilityVerdict::Eligible);
        // A multi-select definition lets the two-agent value reach the field's
        // own check, as a stale definition row would.
        let service = service(
            task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, multi), 0),
            Some(eligibility.clone()),
        );

        let result = service
            .set_entity_property(
                &task_receipt(task_id),
                SystemPropertyKey::AGENT_UUID,
                Some(value),
            )
            .await;

        assert!(
            matches!(result, Err(PropertiesErr::Validation(_))),
            "{result:?}"
        );
        assert!(eligibility.asked().is_empty());
    }
}

#[tokio::test]
async fn clearing_the_agent_needs_no_eligibility() {
    let task_id = Uuid::now_v7();
    let service = service(
        task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 1),
        None,
    );

    let property = service
        .set_entity_property(&task_receipt(task_id), SystemPropertyKey::AGENT_UUID, None)
        .await
        .unwrap();

    assert_eq!(property.value, None);
}

#[tokio::test]
async fn a_host_without_eligibility_refuses_every_agent() {
    let task_id = Uuid::now_v7();
    let service = service(
        task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 0),
        None,
    );

    let result = service
        .set_entity_property(
            &task_receipt(task_id),
            SystemPropertyKey::AGENT_UUID,
            Some(agent_reference(&agent_storage_id())),
        )
        .await;

    assert!(matches!(result, Err(PropertiesErr::Repo(_))), "{result:?}");
}

#[tokio::test]
async fn an_agent_acting_for_a_person_is_judged_as_that_person() {
    let task_id = Uuid::now_v7();
    let eligibility = FakeEligibility::answering(AgentEligibilityVerdict::Eligible);
    let service = service(
        task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 1),
        Some(eligibility.clone()),
    );
    let receipt = EditReceipt::dangerously_assert_bot(
        bot_id::CODEX_BOT_ID.into_storage_id(),
        BotReceiptScope::User {
            acting_user: caller_user_id(),
        },
        &task_id.to_string(),
        AccessEntityType::Document,
    );

    service
        .set_entity_property(
            &receipt,
            SystemPropertyKey::AGENT_UUID,
            Some(agent_reference(&agent_storage_id())),
        )
        .await
        .unwrap();

    assert_eq!(
        eligibility.asked(),
        [(Some(caller_user_id().to_string()), AGENT)]
    );
}

#[tokio::test]
async fn an_internal_write_needs_only_a_runnable_agent() {
    let task_id = Uuid::now_v7();
    let eligibility = FakeEligibility::answering(AgentEligibilityVerdict::Eligible);
    let service = service(
        task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 1),
        Some(eligibility.clone()),
    );

    service
        .set_entity_property(
            &EditReceipt::dangerously_assert_internal_user(
                &task_id.to_string(),
                AccessEntityType::Document,
            ),
            SystemPropertyKey::AGENT_UUID,
            Some(agent_reference(&agent_storage_id())),
        )
        .await
        .unwrap();

    assert_eq!(eligibility.asked(), [(None, AGENT)]);
}

#[tokio::test]
async fn documents_have_no_agent() {
    let mut repo = MockPropertiesRepo::new();
    repo.expect_get_document_sub_types()
        .returning(|_| Box::pin(async { Ok(HashMap::new()) }));
    repo.expect_get_property_definition().returning(|_| {
        Box::pin(async { Ok(Some(definition(SystemPropertyKey::AGENT_UUID, false))) })
    });
    repo.expect_upsert_entity_property().times(0);
    let service = service(
        repo,
        Some(FakeEligibility::answering(
            AgentEligibilityVerdict::Eligible,
        )),
    );

    let result = service
        .set_entity_property(
            &edit_receipt(&Uuid::now_v7().to_string(), EntityType::Document),
            SystemPropertyKey::AGENT_UUID,
            Some(agent_reference(&agent_storage_id())),
        )
        .await;

    assert!(
        matches!(result, Err(PropertiesErr::Validation(_))),
        "{result:?}"
    );
}

#[tokio::test]
async fn assignees_naming_an_agent_are_refused_with_the_agent_field_named() {
    for on_project in [false, true] {
        let task_id = Uuid::now_v7();
        let service = service(
            task_repo(
                task_id,
                definition(SystemPropertyKey::ASSIGNEES_UUID, true),
                0,
            ),
            Some(FakeEligibility::answering(
                AgentEligibilityVerdict::Eligible,
            )),
        );
        let receipt = if on_project {
            edit_receipt("project", EntityType::Initiative)
        } else {
            task_receipt(task_id)
        };

        let result = service
            .set_entity_property(
                &receipt,
                SystemPropertyKey::ASSIGNEES_UUID,
                Some(SetPropertyValue::MultiEntityReference {
                    references: vec![
                        EntityReference::new("macro|person@example.com", EntityType::User),
                        EntityReference::new(agent_storage_id(), EntityType::User),
                    ],
                }),
            )
            .await;

        match result {
            Err(PropertiesErr::Validation(message)) => assert!(message.contains("`agent`")),
            other => panic!("expected a validation error, got {other:?}"),
        }
    }
}

/// A new task's pinned empty Agent attaches only where the task has none:
/// it never upserts over an agent already inherited, and publishes nothing a
/// consumer could read as clearing it.
#[tokio::test]
async fn attaching_an_empty_agent_writes_no_value_and_publishes_nothing() {
    for already_attached in [false, true] {
        let task_id = Uuid::now_v7();
        let mut repo = task_repo(task_id, definition(SystemPropertyKey::AGENT_UUID, false), 0);
        repo.expect_attach_entity_property_if_absent()
            .times(1)
            .withf(move |entity_id, kind, property_id| {
                *entity_id == task_id.to_string()
                    && *kind == EntityType::Task
                    && *property_id == SystemPropertyKey::AGENT_UUID
            })
            .returning(move |_, _, _| Box::pin(async move { Ok(!already_attached) }));
        let event_broker = RecordingEventBroker::default();
        let service = service_with_event_broker(repo, event_broker.clone());

        service
            .attach_entity_property(&task_receipt(task_id), SystemPropertyKey::AGENT_UUID)
            .await
            .unwrap();

        assert!(event_broker.events().is_empty());
    }
}
