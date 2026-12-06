use super::*;
use agent_session::domain::assignment_sessions::{
    MockAssignmentSessionRepo, RunningAssignmentSession,
};
use agent_session::domain::model::AgentSessionId;
use agent_session::domain::tool_actions::SessionActionResult;
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use models_properties::EntityReference;
use std::pin::Pin;
use std::sync::Mutex;

fn agent_value(bot: BotId) -> Option<PropertyValue> {
    Some(PropertyValue::EntityRef(vec![EntityReference::new(
        bot.into_storage_id().as_ref(),
        EntityType::User,
    )]))
}

fn update(
    previous: Option<PropertyValue>,
    value: Option<PropertyValue>,
) -> EntityPropertyUpdatedMetadata {
    EntityPropertyUpdatedMetadata {
        inherited_from_project: None,
        entity_property_id: Uuid::now_v7(),
        entity_id: "task-1".to_owned(),
        entity_type: EntityType::Task,
        property_definition_id: SystemPropertyKey::AGENT_UUID,
        actor_user_id: Some(MacroUserIdStr::try_from_email("changer@example.com").unwrap()),
        actor: None,
        on_behalf_of: None,
        source: None,
        value,
        previous_value: previous,
        updated_at: Utc::now(),
    }
}

fn change(agent: Option<BotId>) -> Option<TaskAgentChanged> {
    Some(TaskAgentChanged {
        task_id: "task-1".to_owned(),
        agent,
    })
}

#[test]
fn replacing_or_clearing_the_agent_is_a_change() {
    let a = agent_value(BotId::TEST_A);
    let b = agent_value(BotId::TEST_B);
    assert_eq!(
        TaskAgentChanged::from_update(&update(a.clone(), b.clone())),
        change(Some(BotId::TEST_B))
    );
    assert_eq!(
        TaskAgentChanged::from_update(&update(a.clone(), None)),
        change(None)
    );
    assert_eq!(
        TaskAgentChanged::from_update(&update(a.clone(), Some(PropertyValue::EntityRef(vec![])))),
        change(None)
    );
    // A writer that couldn't capture the old value still stops the others.
    assert_eq!(
        TaskAgentChanged::from_update(&update(None, b.clone())),
        change(Some(BotId::TEST_B))
    );
    // Saving the agent it already has changes nothing.
    assert_eq!(TaskAgentChanged::from_update(&update(a.clone(), a)), None);
}

#[test]
fn only_a_task_s_agent_is_watched() {
    let mut updated = update(agent_value(BotId::TEST_A), None);
    updated.property_definition_id = SystemPropertyKey::ASSIGNEES_UUID;
    assert_eq!(TaskAgentChanged::from_update(&updated), None);
    let mut updated = update(agent_value(BotId::TEST_A), None);
    updated.entity_type = EntityType::Initiative;
    assert_eq!(TaskAgentChanged::from_update(&updated), None);

    let deleted = |entity_type, property_definition_id| EntityPropertyDeletedMetadata {
        entity_property_id: Uuid::now_v7(),
        entity_id: "task-1".to_owned(),
        entity_type,
        property_definition_id,
        actor_user_id: None,
        actor: None,
        on_behalf_of: None,
    };
    assert_eq!(
        TaskAgentChanged::from_delete(&deleted(EntityType::Task, SystemPropertyKey::AGENT_UUID)),
        change(None)
    );
    assert_eq!(
        TaskAgentChanged::from_delete(&deleted(
            EntityType::Task,
            SystemPropertyKey::ASSIGNEES_UUID
        )),
        None
    );
}

/// Records each stop and answers with a fixed outcome.
#[derive(Default)]
struct Harness {
    stops: Mutex<Vec<(String, Uuid)>>,
    unconfirmed: bool,
}

impl SessionActions for Harness {
    fn execute(
        &self,
        user: MacroUserIdStr<'static>,
        session_id: Uuid,
        action: SessionAction,
    ) -> Pin<Box<dyn Future<Output = Result<SessionActionResult, SessionActionError>> + Send + '_>>
    {
        assert!(matches!(action, SessionAction::Stop));
        self.stops
            .lock()
            .unwrap()
            .push((user.as_ref().to_owned(), session_id));
        let unconfirmed = self.unconfirmed;
        Box::pin(async move {
            if unconfirmed {
                return Err(SessionActionError::Unconfirmed);
            }
            Ok(SessionActionResult {
                session_id,
                message: "Stop accepted.".to_owned(),
                action_id: None,
                status: None,
            })
        })
    }
}

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("assigner@example.com").unwrap()
}

fn running(keep: Option<BotId>) -> MockAssignmentSessionRepo {
    let mut sessions = MockAssignmentSessionRepo::new();
    sessions
        .expect_running_assignment_sessions()
        .once()
        .withf(move |task, kept| task == "task-1" && *kept == keep)
        .returning(|_, _| {
            Box::pin(async {
                Ok(vec![
                    RunningAssignmentSession {
                        id: AgentSessionId::TEST_A,
                        bot_id: BotId::TEST_A,
                        owner: Owner::User(owner()),
                    },
                    // Nobody to stop it as: left running.
                    RunningAssignmentSession {
                        id: AgentSessionId::TEST_B,
                        bot_id: BotId::TEST_A,
                        owner: Owner::Bot(BotId::TEST_A),
                    },
                ])
            })
        });
    sessions
}

#[tokio::test]
async fn replacing_the_agent_stops_the_old_one_as_its_assigner() {
    let harness = Arc::new(Harness::default());
    let stopper = ReplacedAgentStopper::new(running(Some(BotId::TEST_B)), harness.clone());

    stopper
        .stop(&change(Some(BotId::TEST_B)).unwrap())
        .await
        .unwrap();

    assert_eq!(
        *harness.stops.lock().unwrap(),
        [(
            owner().as_ref().to_owned(),
            AgentSessionId::TEST_A.as_uuid()
        )]
    );
}

#[tokio::test]
async fn clearing_the_agent_stops_whatever_runs_and_retries_an_unconfirmed_stop() {
    let harness = Arc::new(Harness {
        unconfirmed: true,
        ..Harness::default()
    });
    let stopper = ReplacedAgentStopper::new(running(None), harness.clone());

    let result = stopper.stop(&change(None).unwrap()).await;

    assert!(matches!(
        result,
        Err(ProcessMessageEventError::StopSession(
            SessionActionError::Unconfirmed
        ))
    ));
}
