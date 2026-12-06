//! At most one agent in a task's or project's Assignees, and only agents the
//! writer may use.

use super::*;
use crate::domain::ports::{AgentAssignees, AssigneeAgent, InitiativeAssigneeService};
use models_properties::EntityReference;
use models_properties::api::requests::SetPropertyValue;
use std::pin::Pin;

const ALPHA: bot_id::BotId = bot_id::BotId::new_from_uuid(Uuid::from_u128(0xA1));
const BETA: bot_id::BotId = bot_id::BotId::new_from_uuid(Uuid::from_u128(0xB2));
const OTHERS: bot_id::BotId = bot_id::BotId::new_from_uuid(Uuid::from_u128(0xC3));
const OTHER_USER: &str = "macro|other@example.com";
const DELETED: bot_id::BotId = bot_id::BotId::new_from_uuid(Uuid::from_u128(0xD4));

/// Who may assign a known agent.
#[derive(Debug, Clone)]
enum Users {
    Anyone,
    Caller,
    Other,
}

/// The bots domain as the test arranges it: Alpha and Beta are the caller's
/// (own or team), Others belongs to someone else, Deleted and classic Macro
/// are no active session agent.
#[derive(Debug)]
struct Agents(Vec<(bot_id::BotId, &'static str, Users)>);

impl Default for Agents {
    fn default() -> Self {
        Self(vec![
            (ALPHA, "Alpha", Users::Caller),
            (BETA, "Beta", Users::Caller),
            (OTHERS, "Others' agent", Users::Other),
            (bot_id::MACRO_NEW_BOT_ID, "Macro", Users::Anyone),
        ])
    }
}

impl AgentAssignees for Agents {
    fn agent<'a>(
        &'a self,
        user: Option<&'a MacroUserIdStr<'static>>,
        bot_id: bot_id::BotId,
    ) -> Pin<Box<dyn Future<Output = Result<Option<AssigneeAgent>, anyhow::Error>> + Send + 'a>>
    {
        Box::pin(async move {
            Ok(self
                .0
                .iter()
                .find(|(id, _, _)| *id == bot_id)
                .map(|(_, name, users)| AssigneeAgent {
                    name: (*name).to_string(),
                    assignable: user.is_some_and(|user| match users {
                        Users::Anyone => true,
                        Users::Caller => *user == caller_user_id(),
                        Users::Other => user.as_ref() == OTHER_USER,
                    }),
                }))
        })
    }
}

#[derive(Debug, Default)]
struct NoSharing;

impl InitiativeAssigneeService for NoSharing {
    fn grant_assignees<'a>(
        &'a self,
        _access: &'a EditReceipt,
        _user_ids: Vec<MacroUserIdStr<'static>>,
    ) -> Pin<Box<dyn Future<Output = Result<(), PropertiesErr>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

fn agent(bot: bot_id::BotId) -> EntityReference {
    EntityReference::new(bot.into_storage_id().as_ref(), EntityType::User)
}

fn person() -> EntityReference {
    EntityReference::new("macro|assignee@example.com", EntityType::User)
}

/// A hosted teammate is a `macro|` user, so it counts as a person.
fn teammate() -> EntityReference {
    EntityReference::new("macro|teammate@example.com", EntityType::User)
}

fn assignees_definition() -> PropertyDefinition {
    PropertyDefinition {
        id: SystemPropertyKey::ASSIGNEES_UUID,
        owner: PropertyOwner::System,
        display_name: "Assignees".into(),
        data_type: DataType::Entity,
        is_multi_select: true,
        specific_entity_type: Some(EntityType::User),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        is_system: true,
        is_metadata: false,
    }
}

/// Which entity the write targets.
#[derive(Debug, Clone, Copy)]
enum Target {
    Task,
    Project,
}

impl Target {
    const ALL: [Self; 2] = [Self::Task, Self::Project];

    fn entity_id(self) -> String {
        match self {
            Self::Task => Uuid::from_u128(0x7A5C).to_string(),
            Self::Project => "project1".to_string(),
        }
    }

    fn storage_type(self) -> EntityType {
        match self {
            Self::Task => EntityType::Task,
            Self::Project => EntityType::Initiative,
        }
    }

    fn receipt_type(self) -> EntityType {
        match self {
            Self::Task => EntityType::Document,
            Self::Project => EntityType::Initiative,
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Project => "project",
        }
    }
}

/// A repository holding `previous` as the target's Assignees, which records
/// whether the write was persisted.
fn repo(
    target: Target,
    previous: Option<Vec<EntityReference>>,
    persists: bool,
) -> MockPropertiesRepo {
    let mut repo = MockPropertiesRepo::new();
    if let Target::Task = target {
        let task_id = Uuid::parse_str(&target.entity_id()).unwrap();
        repo.expect_get_document_sub_types().returning(move |_| {
            Box::pin(async move { Ok(HashMap::from([(task_id, DocumentSubType::Task)])) })
        });
    }
    repo.expect_get_property_definition()
        .returning(|_| Box::pin(async { Ok(Some(assignees_definition())) }));
    let storage_type = target.storage_type();
    repo.expect_get_entity_property_value()
        .withf(move |_, kind, property| {
            *kind == storage_type && *property == SystemPropertyKey::ASSIGNEES_UUID
        })
        .returning(move |_, _, _| {
            let previous = previous.clone().map(PropertyValue::EntityRef);
            Box::pin(async move { Ok(previous) })
        });
    if persists {
        repo.expect_upsert_entity_property()
            .once()
            .return_once(|id, kind, property, value| {
                let snapshot = entity_property_mutation(id, kind, property, value);
                Box::pin(async move { Ok(snapshot) })
            });
    } else {
        repo.expect_upsert_entity_property().never();
    }
    repo
}

fn permissions() -> MockPermissionService {
    let mut permissions = MockPermissionService::new();
    permissions
        .expect_grant_permissions_to_task()
        .returning(|_, _| Box::pin(async { Ok(()) }));
    permissions
}

type Service =
    PropertiesServiceImpl<MockPropertiesRepo, MockPermissionService, MockNotificationService>;

fn service(repo: MockPropertiesRepo) -> Service {
    PropertiesServiceImpl::new(repo, Some(permissions()), None::<MockNotificationService>)
        .with_initiative_assignees(Arc::new(NoSharing))
        .with_agent_assignees(Arc::new(Agents::default()))
}

async fn write(
    service: &Service,
    access: &EditReceipt,
    references: Vec<EntityReference>,
) -> Result<(), PropertiesErr> {
    service
        .set_entity_property(
            access,
            SystemPropertyKey::ASSIGNEES_UUID,
            Some(SetPropertyValue::MultiEntityReference { references }),
        )
        .await
        .map(|_| ())
}

async fn write_as_caller(
    target: Target,
    previous: Option<Vec<EntityReference>>,
    next: Vec<EntityReference>,
    persists: bool,
) -> Result<(), PropertiesErr> {
    let service = service(repo(target, previous, persists));
    write(
        &service,
        &edit_receipt(&target.entity_id(), target.receipt_type()),
        next,
    )
    .await
}

fn refusal(result: Result<(), PropertiesErr>) -> String {
    match result {
        Err(PropertiesErr::Validation(message)) => message,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_second_agent_is_refused_naming_the_one_already_assigned() {
    for target in Target::ALL {
        let result = write_as_caller(
            target,
            Some(vec![person(), agent(ALPHA)]),
            vec![person(), agent(ALPHA), agent(BETA)],
            false,
        )
        .await;
        assert_eq!(
            refusal(result),
            format!(
                "A {} can have one agent: Alpha is already assigned",
                target.noun()
            )
        );
    }
}

#[tokio::test]
async fn an_agent_already_assigned_is_named_only_to_a_writer_who_may_use_it() {
    for target in Target::ALL {
        let result = write_as_caller(
            target,
            Some(vec![agent(OTHERS)]),
            vec![agent(OTHERS), agent(ALPHA)],
            false,
        )
        .await;
        assert_eq!(
            refusal(result),
            format!(
                "A {} can have one agent: remove the current agent first",
                target.noun()
            )
        );
    }
}

#[tokio::test]
async fn two_new_agents_in_one_write_are_refused() {
    for target in Target::ALL {
        let result = write_as_caller(target, None, vec![agent(ALPHA), agent(BETA)], false).await;
        assert_eq!(
            refusal(result),
            format!("A {} can have only one agent", target.noun())
        );
    }
}

#[tokio::test]
async fn replacing_the_agent_in_one_write_is_accepted() {
    for target in Target::ALL {
        write_as_caller(
            target,
            Some(vec![agent(ALPHA), person()]),
            vec![person(), agent(BETA)],
            true,
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_legacy_entity_with_several_agents_stays_editable_while_no_agent_is_added() {
    for target in Target::ALL {
        let legacy = vec![agent(ALPHA), agent(OTHERS)];
        // Adding a person, and removing one of the agents, add no agent.
        write_as_caller(
            target,
            Some(legacy.clone()),
            vec![agent(ALPHA), agent(OTHERS), person()],
            true,
        )
        .await
        .unwrap();
        write_as_caller(target, Some(legacy.clone()), vec![agent(OTHERS)], true)
            .await
            .unwrap();
        // Adding a third agent is still refused.
        let result = write_as_caller(
            target,
            Some(legacy),
            vec![agent(ALPHA), agent(OTHERS), agent(BETA)],
            false,
        )
        .await;
        assert!(refusal(result).contains("can have one agent"));
    }
}

#[tokio::test]
async fn people_and_hosted_teammates_are_not_agents() {
    for target in Target::ALL {
        // A write naming no agent reads nothing and needs no agent facts.
        let mut repo = MockPropertiesRepo::new();
        if let Target::Task = target {
            let task_id = Uuid::parse_str(&target.entity_id()).unwrap();
            repo.expect_get_document_sub_types().returning(move |_| {
                Box::pin(async move { Ok(HashMap::from([(task_id, DocumentSubType::Task)])) })
            });
        }
        repo.expect_get_property_definition()
            .returning(|_| Box::pin(async { Ok(Some(assignees_definition())) }));
        repo.expect_get_entity_property_value().never();
        repo.expect_upsert_entity_property()
            .once()
            .return_once(|id, kind, property, value| {
                let snapshot = entity_property_mutation(id, kind, property, value);
                Box::pin(async move { Ok(snapshot) })
            });
        let service =
            PropertiesServiceImpl::new(repo, Some(permissions()), None::<MockNotificationService>)
                .with_initiative_assignees(Arc::new(NoSharing));
        write(
            &service,
            &edit_receipt(&target.entity_id(), target.receipt_type()),
            vec![person(), teammate(), caller()],
        )
        .await
        .unwrap();
    }
}

fn caller() -> EntityReference {
    EntityReference::new(caller_user_id().as_ref(), EntityType::User)
}

#[tokio::test]
async fn own_team_and_system_agents_can_be_assigned() {
    for target in Target::ALL {
        for bot in [ALPHA, bot_id::MACRO_NEW_BOT_ID] {
            write_as_caller(
                target,
                Some(vec![person()]),
                vec![person(), agent(bot)],
                true,
            )
            .await
            .unwrap();
        }
    }
}

#[tokio::test]
async fn an_agent_the_writer_cannot_use_is_refused() {
    for target in Target::ALL {
        let result = write_as_caller(target, None, vec![agent(OTHERS)], false).await;
        assert_eq!(refusal(result), "You can't assign this agent");
        for gone in [DELETED, bot_id::MACRO_AI_BOT_ID] {
            let result = write_as_caller(target, None, vec![agent(gone)], false).await;
            assert_eq!(refusal(result), "You can't assign this agent");
        }
    }
}

#[tokio::test]
async fn an_agent_already_assigned_is_not_rechecked() {
    for target in Target::ALL {
        // Others' agent was assigned before; keeping it is not adding it.
        write_as_caller(
            target,
            Some(vec![agent(OTHERS)]),
            vec![agent(OTHERS), person()],
            true,
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn a_delegated_agent_assigns_with_the_access_of_the_person_it_acts_for() {
    for target in Target::ALL {
        let bot_receipt = |acting_user: MacroUserIdStr<'static>| {
            EditReceipt::dangerously_assert_bot(
                bot_id::MACRO_NEW_BOT_ID.into_storage_id(),
                BotReceiptScope::User { acting_user },
                &target.entity_id(),
                canonical_entity_type(target.receipt_type()),
            )
        };
        let service = service(repo(target, None, true));
        write(&service, &bot_receipt(caller_user_id()), vec![agent(ALPHA)])
            .await
            .unwrap();
        let service = service_refusing(target);
        let result = write(
            &service,
            &bot_receipt(
                MacroUserIdStr::parse_from_str(OTHER_USER)
                    .unwrap()
                    .into_owned(),
            ),
            vec![agent(ALPHA)],
        )
        .await;
        assert_eq!(refusal(result), "You can't assign this agent");
    }
}

fn service_refusing(target: Target) -> Service {
    service(repo(target, None, false))
}

#[tokio::test]
async fn a_team_scoped_bot_has_no_person_to_assign_an_agent_for() {
    for target in Target::ALL {
        let receipt = EditReceipt::dangerously_assert_bot(
            bot_id::MACRO_NEW_BOT_ID.into_storage_id(),
            BotReceiptScope::Team {
                team_id: Uuid::from_u128(0x7EA),
            },
            &target.entity_id(),
            canonical_entity_type(target.receipt_type()),
        );
        let result = write(&service_refusing(target), &receipt, vec![agent(ALPHA)]).await;
        assert_eq!(refusal(result), "You can't assign this agent");
    }
}

#[tokio::test]
async fn internal_writes_skip_the_access_rule_but_not_the_one_agent_rule() {
    for target in Target::ALL {
        let internal = |entity_id: &str| {
            EditReceipt::try_new(
                EntityAccessAuth::Internal,
                Entity {
                    entity_id: entity_id.to_string(),
                    entity_type: canonical_entity_type(target.receipt_type()),
                },
                EntityPermission::AccessLevel {
                    access_level: AccessLevel::Owner,
                },
            )
            .unwrap()
        };
        let service = service(repo(target, None, true));
        write(
            &service,
            &internal(&target.entity_id()),
            vec![agent(OTHERS)],
        )
        .await
        .unwrap();
        let result = write(
            &service_refusing(target),
            &internal(&target.entity_id()),
            vec![agent(ALPHA), agent(BETA)],
        )
        .await;
        assert!(refusal(result).contains("only one agent"));
    }
}

#[tokio::test]
async fn adding_an_agent_without_agent_facts_fails_closed() {
    for target in Target::ALL {
        let service = PropertiesServiceImpl::new(
            repo(target, None, false),
            Some(permissions()),
            None::<MockNotificationService>,
        )
        .with_initiative_assignees(Arc::new(NoSharing));
        let result = write(
            &service,
            &edit_receipt(&target.entity_id(), target.receipt_type()),
            vec![agent(ALPHA)],
        )
        .await;
        assert!(matches!(
            result,
            Err(PropertiesErr::PermissionServiceNotConfigured)
        ));
    }
}

#[tokio::test]
async fn a_new_entitys_assignees_follow_the_same_rules() {
    let assignees =
        |references: Vec<EntityReference>| SetPropertyValue::MultiEntityReference { references };
    for target in Target::ALL {
        // Nothing exists yet, so nothing is read.
        let mut repo = MockPropertiesRepo::new();
        repo.expect_get_entity_property_value().never();
        let service = service(repo);
        let check = |user: Option<MacroUserIdStr<'static>>, references| {
            let value = assignees(references);
            let service = &service;
            async move {
                service
                    .check_new_entity_assignees(user.as_ref(), target.storage_type(), &value)
                    .await
            }
        };
        let me = Some(caller_user_id());
        check(me.clone(), vec![person(), agent(ALPHA)])
            .await
            .unwrap();
        check(me.clone(), vec![person(), teammate()]).await.unwrap();
        assert_eq!(
            refusal(check(me.clone(), vec![agent(ALPHA), agent(BETA)]).await),
            format!("A {} can have only one agent", target.noun())
        );
        assert_eq!(
            refusal(check(me, vec![agent(OTHERS)]).await),
            "You can't assign this agent"
        );
        // A bot creating for a team has no person to assign an agent for.
        assert_eq!(
            refusal(check(None, vec![agent(ALPHA)]).await),
            "You can't assign this agent"
        );
    }
}
