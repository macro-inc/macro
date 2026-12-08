use super::*;
use crate::service::test::{
    TestService, USER, configuration, inbox_service, service, stored_actions, user,
};
use entity_access_core::models::EntityType;
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};

#[derive(Default)]
struct FakeTemplates {
    templates: Mutex<HashMap<Uuid, RoutineTemplate>>,
}

impl RoutineTemplateRepo for FakeTemplates {
    async fn upsert_template(&self, snapshot: TemplateSnapshot) -> Result<RoutineTemplate> {
        let now = Utc::now();
        let template = RoutineTemplate {
            id: snapshot.action_id,
            author: Owner::User(user()),
            name: snapshot.name,
            description: snapshot.description,
            trigger: snapshot.trigger,
            task: snapshot.task,
            variables: snapshot.variables,
            active_count: 0,
            created_at: now,
            updated_at: now,
            appearance: snapshot.appearance,
        };
        self.templates
            .lock()
            .unwrap()
            .insert(template.id, template.clone());
        Ok(template)
    }

    async fn delete_template(&self, id: &Uuid) -> Result<()> {
        self.templates.lock().unwrap().remove(id);
        Ok(())
    }

    async fn get_template(&self, id: &Uuid) -> Result<Option<RoutineTemplate>> {
        Ok(self.templates.lock().unwrap().get(id).cloned())
    }
}

type Templates = RoutineTemplateServiceImpl<TestService, FakeTemplates, FakeFeatureFlags>;

fn templates(actions: &Arc<TestService>) -> Templates {
    let mut flags = FakeFeatureFlags::default();
    for viewer in [user(), other_user()] {
        flags.set(
            viewer,
            Ok(FlagSnapshot::new([(
                ROUTINE_SHARING_FLAG.to_owned(),
                FlagValue::Boolean(true),
            )])),
        );
    }
    RoutineTemplateServiceImpl::new(
        Arc::clone(actions),
        Arc::new(FakeTemplates::default()),
        Some(flags),
    )
}

fn owner_receipt(user: MacroUserIdStr<'static>, id: Uuid) -> EntityAccessReceipt<OwnerAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user,
        &id.to_string(),
        EntityType::ScheduledAction,
    )
}

fn other_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|activator@macro.com".to_owned()).unwrap()
}

async fn create_routine(actions: &TestService) -> Uuid {
    actions
        .create_action(&CreationPrincipal::User(user()), configuration(false))
        .await
        .unwrap()
        .id
        .unwrap()
}

fn share_input() -> ShareRoutineTemplate {
    ShareRoutineTemplate {
        description: "  Summarizes the week  ".into(),
        variables: vec![TemplateVariable::User {
            id: USER.into(),
            label: "Eric".into(),
            fill: VariableFill::Activator,
        }],
    }
}

#[tokio::test]
async fn sharing_snapshots_the_routine_and_activation_points_back_at_it() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    let appearance = EntityAppearance {
        icon: Some(entity_kind::AppearanceIcon::Emoji {
            value: "🌿".into()
        }),
        color: Some(entity_kind::AppearanceColor::Green),
    };
    actions
        .set_appearance(owner_receipt(user(), id), appearance.clone())
        .await
        .unwrap();

    let shared = templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    assert_eq!(shared.id, id);
    assert_eq!(shared.name, "routine");
    assert_eq!(shared.description, "Summarizes the week");
    assert_eq!(shared.task, configuration(false).task);
    assert_eq!(shared.appearance, appearance);
    actions
        .set_appearance(owner_receipt(user(), id), EntityAppearance::default())
        .await
        .unwrap();
    assert_eq!(
        templates.get_template(&other_user(), id).await.unwrap().id,
        id
    );

    let activated = templates
        .activate_template(
            &CreationPrincipal::User(other_user()),
            id,
            configuration(false),
            Requester::Person,
        )
        .await
        .unwrap();
    assert_eq!(activated.template_id, Some(id));
    assert!(activated.owner.is_user(&other_user()));
    assert_eq!(activated.appearance, appearance);
    assert_eq!(
        actions
            .get_action(&owner_receipt(other_user(), activated.id.unwrap()))
            .await
            .unwrap()
            .appearance,
        appearance
    );
    assert_eq!(
        activated.configuration_revision,
        crate::event_runs::ConfigurationRevision::INITIAL
    );
    assert_eq!(activated.created_at, activated.updated_at);
}

#[tokio::test]
async fn a_shared_routine_never_operates_as_whoever_activates_it() {
    let actions = service(false);
    let templates = templates(&actions);
    let mut routine = configuration(false);
    routine.task = serde_json::json!({
        "steps": [{ "type": "agent", "model": "model", "instructions": "Summarize" }],
        "dangerously_operate_as_user": true,
    });
    let id = actions
        .create_action_from(
            &CreationPrincipal::User(user()),
            routine,
            crate::models::RunCaller {
                cascade: None,
                routine: None,
                correlation: None,
                requester: Requester::Person,
            },
            None,
        )
        .await
        .unwrap()
        .into_action()
        .id
        .unwrap();

    let shared = templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();

    assert_eq!(
        shared.task,
        serde_json::json!({
            "steps": [{ "type": "agent", "model": "model", "instructions": "Summarize" }],
        })
    );
}

#[tokio::test]
async fn only_the_owner_can_share_or_stop_sharing() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;

    let error = templates
        .share_template(owner_receipt(other_user(), id), share_input())
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::NotFound)
    ));

    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    let error = templates
        .unshare_template(owner_receipt(other_user(), id))
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::NotFound)
    ));
    assert!(templates.get_template(&user(), id).await.is_ok());
}

#[tokio::test]
async fn activating_an_unshared_routine_creates_nothing() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    templates
        .unshare_template(owner_receipt(user(), id))
        .await
        .unwrap();

    let error = templates
        .activate_template(
            &CreationPrincipal::User(other_user()),
            id,
            configuration(false),
            Requester::Person,
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<ActionPolicyError>(),
        Some(ActionPolicyError::NotFound)
    ));
}

#[tokio::test]
async fn rejects_an_oversized_description() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;

    let error = templates
        .share_template(
            owner_receipt(user(), id),
            ShareRoutineTemplate {
                description: "a".repeat(MAX_DESCRIPTION_CHARS + 1),
                variables: vec![],
            },
        )
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<TemplateInputError>(),
        Some(&TemplateInputError::DescriptionTooLong)
    );
    assert!(templates.get_template(&user(), id).await.is_err());
}

#[tokio::test]
async fn a_routine_started_with_inputs_is_not_shared() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = actions
        .create_action(
            &CreationPrincipal::User(user()),
            ActionConfiguration {
                automated_runs: None,
                armed_by: None,
                task: serde_json::json!({
                    "steps": [{ "type": "agent", "model": "model", "instructions": "Check the thread" }],
                    "inputs": [{ "name": "threadId", "type": "text", "value": "t1" }],
                }),
                ..configuration(false)
            },
        )
        .await
        .unwrap()
        .id
        .unwrap();

    let error = templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap_err();
    assert_eq!(
        error.downcast_ref::<TemplateInputError>(),
        Some(&TemplateInputError::StartedWithInputs)
    );
}

#[tokio::test]
async fn rejects_a_nul_in_the_description_or_a_variable() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;

    for input in [
        ShareRoutineTemplate {
            description: "Summarizes\u{0} the week".into(),
            ..share_input()
        },
        ShareRoutineTemplate {
            variables: vec![TemplateVariable::User {
                id: USER.into(),
                label: "Revi\u{0}ewer".into(),
                fill: VariableFill::Activator,
            }],
            ..share_input()
        },
    ] {
        let error = templates
            .share_template(owner_receipt(user(), id), input)
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<TemplateInputError>(),
            Some(&TemplateInputError::NulCharacter)
        );
    }
    assert!(templates.get_template(&user(), id).await.is_err());
}

#[tokio::test]
async fn disabled_missing_or_failed_flags_block_templates_but_preserve_routines_and_unsharing() {
    for evaluation in [
        None,
        Some(Ok(FlagSnapshot::default())),
        Some(Ok(FlagSnapshot::new([(
            ROUTINE_SHARING_FLAG.to_owned(),
            FlagValue::Boolean(false),
        )]))),
        Some(Err("PostHog unavailable".to_owned())),
    ] {
        let actions = service(false);
        let mut templates = templates(&actions);
        let id = create_routine(&actions).await;
        let shared = templates
            .share_template(owner_receipt(user(), id), share_input())
            .await
            .unwrap();
        let activated = templates
            .activate_template(
                &CreationPrincipal::User(other_user()),
                id,
                configuration(false),
                Requester::Person,
            )
            .await
            .unwrap();

        templates.flags = evaluation.map(|result| {
            let mut flags = FakeFeatureFlags::default();
            flags.set(user(), result.clone());
            flags.set(other_user(), result);
            flags
        });
        let mut replacement = share_input();
        replacement.description = "Must not publish".to_owned();
        let errors = [
            templates
                .share_template(owner_receipt(user(), id), replacement)
                .await
                .unwrap_err(),
            templates.get_template(&other_user(), id).await.unwrap_err(),
            templates
                .activate_template(
                    &CreationPrincipal::User(other_user()),
                    id,
                    configuration(false),
                    Requester::Person,
                )
                .await
                .unwrap_err(),
        ];
        for error in errors {
            assert!(matches!(
                error.downcast_ref::<ActionPolicyError>(),
                Some(ActionPolicyError::NotFound)
            ));
        }
        assert_eq!(
            templates
                .templates
                .get_template(&id)
                .await
                .unwrap()
                .unwrap()
                .description,
            shared.description
        );
        let copies: Vec<_> = stored_actions(&actions)
            .into_iter()
            .filter(|action| action.owner.is_user(&other_user()))
            .collect();
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].id, activated.id);
        assert_eq!(copies[0].enabled, activated.enabled);
        assert!(actions.get_action(&owner_receipt(user(), id)).await.is_ok());

        templates
            .unshare_template(owner_receipt(user(), id))
            .await
            .unwrap();
        assert!(
            templates
                .templates
                .get_template(&id)
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            actions
                .get_action(&owner_receipt(other_user(), activated.id.unwrap()))
                .await
                .is_ok()
        );
    }
}

#[tokio::test]
async fn templates_use_the_viewer_and_activating_users_rollout() {
    let actions = service(false);
    let mut templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    templates
        .flags
        .as_mut()
        .unwrap()
        .set(other_user(), Ok(FlagSnapshot::default()));

    assert!(templates.get_template(&user(), id).await.is_ok());
    assert!(templates.get_template(&other_user(), id).await.is_err());
    assert!(
        templates
            .activate_template(
                &CreationPrincipal::BotForUser {
                    bot: bot_id::BotId::TEST_A,
                    user: other_user()
                },
                id,
                configuration(false),
                Requester::Person,
            )
            .await
            .is_err()
    );
    let stored = stored_actions(&actions);
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].id, Some(id));
}

/// The publisher's inbox, which nobody else receives mail in.
struct PublisherInbox;

const PUBLISHER_INBOX: &str = "01900000-0000-7000-8000-0000000000b1";

#[async_trait::async_trait]
impl crate::ports::OwnerInboxes for PublisherInbox {
    async fn among(
        &self,
        owner: &MacroUserIdStr<'_>,
        inboxes: &[Uuid],
    ) -> std::result::Result<Vec<Uuid>, crate::ports::OwnerInboxesError> {
        let publisher_inbox: Uuid = PUBLISHER_INBOX.parse().unwrap();
        Ok(inboxes
            .iter()
            .copied()
            .filter(|inbox| owner.as_ref() == user().as_ref() && *inbox == publisher_inbox)
            .collect())
    }
}

#[tokio::test]
async fn a_shared_routine_watches_every_inbox_of_whoever_activates_it() {
    let actions = inbox_service(Arc::new(PublisherInbox));
    let templates = templates(&actions);
    let picking = ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        trigger: serde_json::from_value(serde_json::json!({
            "type": "events",
            "filters": [{"events": ["email.message_received"], "inboxes": [PUBLISHER_INBOX]}]
        }))
        .unwrap(),
        ..configuration(true)
    };
    let id = actions
        .create_action(&CreationPrincipal::User(user()), picking)
        .await
        .unwrap()
        .id
        .unwrap();

    let shared = templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    let every_inbox: ActionTrigger = serde_json::from_value(serde_json::json!({
        "type": "events",
        "filters": [{"events": ["email.message_received"]}]
    }))
    .unwrap();
    assert_eq!(shared.trigger, every_inbox);

    let activated = templates
        .activate_template(
            &CreationPrincipal::User(other_user()),
            id,
            ActionConfiguration {
                automated_runs: None,
                armed_by: None,
                trigger: shared.trigger,
                ..configuration(true)
            },
            Requester::Person,
        )
        .await
        .unwrap();
    assert_eq!(activated.trigger, every_inbox);
}

#[tokio::test]
async fn a_shared_routine_carries_its_sub_routines() {
    let actions = service(false);
    let templates = templates(&actions);
    let sub_routines = serde_json::json!([{
        "id": "check_replies",
        "name": "Check for replies",
        "trigger": { "type": "once", "after_minutes": 60 },
        "inputs": [{ "name": "threadId", "type": "text" }],
        "steps": [{ "type": "agent", "model": "model", "instructions": "Nudge the sender" }],
    }]);
    let mut routine = configuration(false);
    routine.task = serde_json::json!({
        "steps": [{ "type": "agent", "model": "model", "instructions": "Summarize" }],
        "sub_routines": sub_routines,
    });
    let id = actions
        .create_action(&CreationPrincipal::User(user()), routine)
        .await
        .unwrap()
        .id
        .unwrap();

    let shared = templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();

    assert_eq!(shared.task["sub_routines"], sub_routines);
}
