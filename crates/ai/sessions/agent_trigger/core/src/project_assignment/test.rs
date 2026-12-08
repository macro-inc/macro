use super::*;
use crate::fanout::FanoutGuard;
use channel_sender::ChannelSender;
use chrono::Utc;
use entity_access_core::models::{
    AccessLevel, Entity, EntityAccessReceipt, EntityPermission, RequiredPermission,
};
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use project_core::events::InitiativeEventActor;
use properties_types::shared::EntityReference;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("assigner@example.com").unwrap()
}

fn project_value(project: Option<InitiativeId>) -> Option<PropertyValue> {
    project.map(|project| {
        PropertyValue::EntityRef(vec![EntityReference {
            entity_id: project.to_string(),
            entity_type: PropertyEntityType::Initiative,
            specific_message_id: None,
        }])
    })
}

fn update(
    previous: Option<InitiativeId>,
    project: Option<InitiativeId>,
) -> EntityPropertyUpdatedMetadata {
    EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::now_v7(),
        entity_id: "task".to_owned(),
        entity_type: PropertyEntityType::Task,
        property_definition_id: SystemPropertyKey::PROJECT_UUID,
        actor_user_id: Some(user()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value: project_value(project),
        previous_value: project_value(previous),
        updated_at: Utc::now(),
    }
}

fn added(project: InitiativeId) -> ProjectTaskAdded {
    ProjectTaskAdded::from_update(&update(None, Some(project)), None).unwrap()
}

fn receipt<T: RequiredPermission>(id: String, entity_type: EntityType) -> EntityAccessReceipt<T> {
    EntityAccessReceipt::try_new_authenticated_user(
        user(),
        Entity {
            entity_id: id,
            entity_type,
        },
        EntityPermission::AccessLevel {
            access_level: AccessLevel::Edit,
        },
    )
    .unwrap()
}

fn allowed_receipts(
    _: &InitiativeEventActor,
    project: InitiativeId,
    task: &str,
) -> std::pin::Pin<
    Box<dyn Future<Output = Result<Option<(ViewReceipt, EditReceipt)>, AccessError>> + Send>,
> {
    let receipts = (
        receipt(project.to_string(), EntityType::Initiative),
        receipt(task.to_owned(), EntityType::Document),
    );
    Box::pin(async move { Ok(Some(receipts)) })
}

fn current_membership(project: Option<InitiativeId>) -> MockProjectMemberships {
    let mut memberships = MockProjectMemberships::new();
    memberships
        .expect_memberships()
        .once()
        .withf(|ids| ids == &["task"])
        .return_once(move |_| {
            Box::pin(async move {
                Ok(project
                    .map(|project| HashMap::from([("task".to_owned(), project)]))
                    .unwrap_or_default())
            })
        });
    memberships
}

#[test]
fn additions_and_moves_are_read_from_project_updates() {
    let project = InitiativeId::generate();
    let previous = InitiativeId::generate();

    let joined = ProjectTaskAdded::from_update(&update(None, Some(project)), None).unwrap();
    assert_eq!(joined.task_id, "task");
    assert_eq!(joined.project_id, project);
    assert_eq!(joined.actor.actor.as_user(), Some(&user()));
    assert_eq!(joined.actor.on_behalf_of, None);
    assert_eq!(
        ProjectTaskAdded::from_update(&update(Some(previous), Some(project)), None)
            .unwrap()
            .project_id,
        project
    );

    let mut delegated = update(None, Some(project));
    delegated.actor_user_id = None;
    delegated.actor = Some(ChannelSender::new_from_bot(bot_id::BotId::TEST_A));
    delegated.on_behalf_of = Some(user());
    let delegated = ProjectTaskAdded::from_update(&delegated, None).unwrap();
    assert!(delegated.actor.actor.as_bot().is_some());
    assert_eq!(delegated.actor.on_behalf_of, Some(user()));
}

#[test]
fn removals_unchanged_saves_other_properties_and_unattributed_writes_are_ignored() {
    let project = InitiativeId::generate();
    assert!(ProjectTaskAdded::from_update(&update(Some(project), None), None).is_none());
    assert!(ProjectTaskAdded::from_update(&update(Some(project), Some(project)), None).is_none());

    let mut other_property = update(None, Some(project));
    other_property.property_definition_id = SystemPropertyKey::ASSIGNEES_UUID;
    assert!(ProjectTaskAdded::from_update(&other_property, None).is_none());

    let mut not_a_task = update(None, Some(project));
    not_a_task.entity_type = PropertyEntityType::Document;
    assert!(ProjectTaskAdded::from_update(&not_a_task, None).is_none());

    let mut unattributed = update(None, Some(project));
    unattributed.actor_user_id = None;
    assert!(ProjectTaskAdded::from_update(&unattributed, None).is_none());
}

/// Giving a project an agent, replacing it or removing it changes no task:
/// only a task joining the project inherits it, and nothing assigns or
/// starts an agent on the project's tasks.
#[test]
fn a_projects_own_assignees_change_touches_no_task() {
    let agent = |bot: bot_id::BotId| EntityReference {
        entity_id: bot.into_storage_id().as_ref().to_owned(),
        entity_type: PropertyEntityType::User,
        specific_message_id: None,
    };
    for (previous, next) in [
        (vec![], vec![agent(bot_id::BotId::TEST_A)]),
        (
            vec![agent(bot_id::BotId::TEST_A)],
            vec![agent(bot_id::BotId::TEST_B)],
        ),
        (vec![agent(bot_id::BotId::TEST_A)], vec![]),
    ] {
        let project_assignees = EntityPropertyUpdatedMetadata {
            entity_id: InitiativeId::generate().to_string(),
            entity_type: PropertyEntityType::Initiative,
            property_definition_id: SystemPropertyKey::ASSIGNEES_UUID,
            value: Some(PropertyValue::EntityRef(next)),
            previous_value: Some(PropertyValue::EntityRef(previous)),
            ..update(None, None)
        };
        assert!(ProjectTaskAdded::from_update(&project_assignees, None).is_none());
        assert!(
            crate::task_assignment::TaskAssignment::from_update(
                Uuid::now_v7(),
                &project_assignees,
                None
            )
            .is_none()
        );
    }
}

#[tokio::test]
async fn an_addition_inherits_with_its_own_receipts() {
    let project = InitiativeId::generate();
    let mut access = MockProjectAssignmentAccess::new();
    access
        .expect_receipts()
        .once()
        .withf(move |actor, id, task| {
            actor.actor.as_user() == Some(&user()) && *id == project && task == "task"
        })
        .returning(allowed_receipts);
    let mut properties = MockProjectAgentInheritance::new();
    properties
        .expect_inherit()
        .once()
        .withf(move |source, target| {
            source.entity().entity_id == project.to_string() && target.entity().entity_id == "task"
        })
        .returning(|_, _| Box::pin(async { Ok(()) }));
    ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
        .process(&added(project), &no_chain())
        .await
        .unwrap();
}

/// A guard that finds no agent chain behind any invocation.
fn no_chain() -> FanoutGuard<agent_session_core::lineage::MockSessionLineageRepo> {
    FanoutGuard::new(
        std::sync::Arc::new(crate::fanout::test::Invocations::default()),
        agent_session_core::lineage::MockSessionLineageRepo::new(),
        crate::fanout::MAX_FANOUT_DEPTH,
    )
}

/// A guard for which `correlation` ran in a session of a chain whose root
/// is, or is not, an agent teammate.
fn chain_of(
    correlation: Uuid,
    teammate: bool,
) -> FanoutGuard<agent_session_core::lineage::MockSessionLineageRepo> {
    let session = Uuid::now_v7();
    let mut lineage = agent_session_core::lineage::MockSessionLineageRepo::new();
    lineage.expect_acting_session().returning(move |_| {
        Box::pin(async move {
            Ok(Some(agent_session_core::lineage::ActingSession {
                session,
                root: trigger_context::origin::Root::Person { user: user() },
                depth: 1,
            }))
        })
    });
    lineage
        .expect_is_teammate()
        .returning(move |_| Box::pin(async move { Ok(teammate) }));
    FanoutGuard::new(
        std::sync::Arc::new(crate::fanout::test::Invocations::of(correlation, session)),
        lineage,
        crate::fanout::MAX_FANOUT_DEPTH,
    )
}

async fn inherited_under(teammate: bool) -> Option<Uuid> {
    let project = InitiativeId::generate();
    let correlation = Uuid::now_v7();
    let mut access = MockProjectAssignmentAccess::new();
    access.expect_receipts().once().returning(allowed_receipts);
    let current = std::sync::Arc::new(std::sync::Mutex::new(None));
    let seen = current.clone();
    let mut properties = MockProjectAgentInheritance::new();
    properties.expect_inherit().once().returning(move |_, _| {
        let seen = seen.clone();
        Box::pin(async move {
            // The assignment event is built while this runs, and names
            // whatever invocation is current then.
            *seen.lock().unwrap() = agent_attribution::context::current();
            Ok(())
        })
    });
    let addition =
        ProjectTaskAdded::from_update(&update(None, Some(project)), Some(correlation)).unwrap();

    ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
        .process(&addition, &chain_of(correlation, teammate))
        .await
        .unwrap();
    let inherited = *current.lock().unwrap();
    inherited.inspect(|id| assert_eq!(*id, correlation))
}

#[tokio::test]
async fn an_agent_s_addition_in_a_teammate_s_chain_inherits_under_its_invocation() {
    assert!(inherited_under(true).await.is_some());
}

#[tokio::test]
async fn another_agent_s_addition_inherits_as_a_plain_write() {
    assert_eq!(inherited_under(false).await, None);
}

/// A routine run's move inherits its assignments inside the run's chain:
/// the assignment event names the same routine and cascade.
#[tokio::test]
async fn a_routine_run_s_addition_inherits_under_its_cascade() {
    let project = InitiativeId::generate();
    let routine = Uuid::now_v7();
    let cascade = agent_attribution::Cascade::root(Uuid::now_v7(), routine);
    let mut access = MockProjectAssignmentAccess::new();
    access.expect_receipts().once().returning(allowed_receipts);
    let current = std::sync::Arc::new(std::sync::Mutex::new(None));
    let seen = current.clone();
    let mut properties = MockProjectAgentInheritance::new();
    properties.expect_inherit().once().returning(move |_, _| {
        let seen = seen.clone();
        Box::pin(async move {
            *seen.lock().unwrap() = Some((
                agent_attribution::context::current_routine(),
                agent_attribution::context::current_cascade(),
            ));
            Ok(())
        })
    });
    let addition = ProjectTaskAdded::from_update(&update(None, Some(project)), None)
        .unwrap()
        .caused_by(Some(routine), Some(cascade));

    ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
        .process(&addition, &chain_of(Uuid::now_v7(), false))
        .await
        .unwrap();
    assert_eq!(
        *current.lock().unwrap(),
        Some((Some(routine), Some(cascade)))
    );
}

#[tokio::test]
async fn superseded_additions_are_skipped() {
    let project = InitiativeId::generate();
    for current in [Some(InitiativeId::generate()), None] {
        ProjectAssignmentService::new(
            MockProjectAgentInheritance::new(),
            current_membership(current),
            MockProjectAssignmentAccess::new(),
        )
        .process(&added(project), &no_chain())
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn revoked_access_skips_the_task() {
    let project = InitiativeId::generate();
    let mut access = MockProjectAssignmentAccess::new();
    access
        .expect_receipts()
        .once()
        .returning(|_, _, _| Box::pin(async { Ok(None) }));
    ProjectAssignmentService::new(
        MockProjectAgentInheritance::new(),
        current_membership(Some(project)),
        access,
    )
    .process(&added(project), &no_chain())
    .await
    .unwrap();
}

#[tokio::test]
async fn bots_without_a_delegating_user_do_nothing() {
    let project = InitiativeId::generate();
    let mut addition = added(project);
    addition.actor = InitiativeEventActor {
        actor: ChannelSender::new_from_bot(bot_id::BotId::TEST_A),
        on_behalf_of: None,
    };
    ProjectAssignmentService::new(
        MockProjectAgentInheritance::new(),
        MockProjectMemberships::new(),
        MockProjectAssignmentAccess::new(),
    )
    .process(&addition, &no_chain())
    .await
    .unwrap();
}

#[tokio::test]
async fn delegated_additions_recheck_the_delegating_users_access() {
    let project = InitiativeId::generate();
    let mut addition = added(project);
    addition.actor = InitiativeEventActor {
        actor: ChannelSender::new_from_bot(bot_id::BotId::TEST_A),
        on_behalf_of: Some(user()),
    };
    let mut access = MockProjectAssignmentAccess::new();
    access
        .expect_receipts()
        .once()
        .withf(|actor, _, _| actor.on_behalf_of.as_ref() == Some(&user()))
        .returning(allowed_receipts);
    let mut properties = MockProjectAgentInheritance::new();
    properties
        .expect_inherit()
        .once()
        .returning(|_, _| Box::pin(async { Ok(()) }));
    ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
        .process(&addition, &no_chain())
        .await
        .unwrap();
}

#[tokio::test]
async fn inheritance_failure_is_propagated_for_retry() {
    let project = InitiativeId::generate();
    let mut access = MockProjectAssignmentAccess::new();
    access.expect_receipts().once().returning(allowed_receipts);
    let mut properties = MockProjectAgentInheritance::new();
    properties.expect_inherit().once().returning(|_, _| {
        Box::pin(async { Err(PropertiesErr::Repo(anyhow::anyhow!("database unavailable"))) })
    });
    assert!(matches!(
        ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
            .process(&added(project), &no_chain())
            .await,
        Err(ProjectAssignmentError::Properties(_))
    ));
}

#[tokio::test]
async fn invalid_assignments_are_skipped_instead_of_retried() {
    for failure in [
        PropertiesErr::Validation("invalid stored assignees".into()),
        PropertiesErr::PermissionDenied,
        PropertiesErr::NotFound,
    ] {
        let project = InitiativeId::generate();
        let mut access = MockProjectAssignmentAccess::new();
        access.expect_receipts().once().returning(allowed_receipts);
        let mut properties = MockProjectAgentInheritance::new();
        properties
            .expect_inherit()
            .once()
            .return_once(move |_, _| Box::pin(async move { Err(failure) }));
        ProjectAssignmentService::new(properties, current_membership(Some(project)), access)
            .process(&added(project), &no_chain())
            .await
            .unwrap();
    }
}

#[test]
fn denied_access_is_skipped_but_broken_access_checks_are_retried() {
    assert!(
        current_access::<()>(Err(AccessError::Unauthorized))
            .unwrap()
            .is_none()
    );
    assert!(
        current_access::<()>(Err(AccessError::NotFound("unassigned")))
            .unwrap()
            .is_none()
    );
    assert!(current_access::<()>(Err(AccessError::internal("failed"))).is_err());
    assert_eq!(current_access(Ok(42)).unwrap(), Some(42));
}
