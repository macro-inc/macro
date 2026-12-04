use super::*;
use crate::domain::ports::{TemplateUpdateObserver, TemplateUpdated};
use crate::domain::service::test::{
    TestService, USER, configuration, inbox_service, refuse_template_versions, service,
    stored_actions, stored_template_version, user,
};
use entity_access::domain::models::EntityType;
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};
use macro_user_id::user_id::MacroUserIdStr;
use std::collections::HashMap;
use std::sync::Mutex;

/// Templates in memory, versioned as the PostgreSQL store versions them, with
/// routines activated from them read from the actions service's store.
pub(crate) struct FakeTemplates {
    actions: Arc<TestService>,
    templates: Mutex<HashMap<Uuid, RoutineTemplate>>,
    history: Mutex<HashMap<(Uuid, i64), RoutineTemplate>>,
    /// The latest version each routine's owner ignored; the version a
    /// routine follows is kept with its row in the actions service's store.
    ignored: Mutex<HashMap<Uuid, i64>>,
}

impl RoutineTemplateRepo for FakeTemplates {
    async fn upsert_template(&self, snapshot: TemplateSnapshot) -> Result<PublishedTemplate> {
        let now = Utc::now();
        let mut templates = self.templates.lock().unwrap();
        let prior = templates.get(&snapshot.action_id).cloned();
        // Unsharing keeps the history, so sharing again continues it.
        let kept = self
            .history
            .lock()
            .unwrap()
            .values()
            .filter(|kept| kept.id == snapshot.action_id)
            .max_by_key(|kept| kept.version)
            .cloned();
        let same = |stored: &RoutineTemplate| {
            (
                &stored.name,
                &stored.description,
                &stored.trigger,
                &stored.task,
            ) == (
                &snapshot.name,
                &snapshot.description,
                &snapshot.trigger,
                &snapshot.task,
            )
        };
        let previous = prior.as_ref().or(kept.as_ref());
        let version = match previous {
            Some(stored) if same(stored) => stored.version,
            Some(stored) => stored.version + 1,
            None => 1,
        };
        let version_changed = previous.is_some_and(|stored| version > stored.version);
        let template = RoutineTemplate {
            id: snapshot.action_id,
            author: Owner::User(user()),
            name: snapshot.name,
            description: snapshot.description,
            trigger: snapshot.trigger,
            task: snapshot.task,
            variables: snapshot.variables,
            version,
            active_count: 0,
            created_at: prior.as_ref().map_or(now, |prior| prior.created_at),
            updated_at: now,
            appearance: snapshot.appearance,
        };
        templates.insert(template.id, template.clone());
        self.history
            .lock()
            .unwrap()
            .entry((template.id, version))
            .or_insert_with(|| template.clone());
        Ok(PublishedTemplate {
            version_changed,
            template,
        })
    }

    async fn delete_template(&self, id: &Uuid) -> Result<()> {
        self.templates.lock().unwrap().remove(id);
        Ok(())
    }

    async fn get_template(&self, id: &Uuid) -> Result<Option<RoutineTemplate>> {
        Ok(self.templates.lock().unwrap().get(id).cloned())
    }

    async fn get_template_version(
        &self,
        id: &Uuid,
        version: i64,
    ) -> Result<Option<RoutineTemplate>> {
        let Some(current) = self.templates.lock().unwrap().get(id).cloned() else {
            return Ok(None);
        };
        Ok(self
            .history
            .lock()
            .unwrap()
            .get(&(*id, version))
            .map(|kept| RoutineTemplate {
                variables: current.variables,
                appearance: current.appearance,
                ..kept.clone()
            }))
    }

    async fn derived_routines(
        &self,
        template_id: &Uuid,
        limit: usize,
    ) -> Result<Vec<DerivedRoutine>> {
        let mut derived: Vec<ScheduledAction> = stored_actions(&self.actions)
            .into_iter()
            .filter(|action| action.template_id == Some(*template_id))
            .collect();
        derived.sort_by_key(|action| (action.created_at, action.id));
        Ok(derived
            .into_iter()
            .take(limit)
            .map(|action| DerivedRoutine {
                id: action.id.unwrap(),
                name: action.name,
                owner: action.owner,
            })
            .collect())
    }

    async fn template_versions(&self, routine_id: &Uuid) -> Result<TemplateVersions> {
        Ok(TemplateVersions {
            accepted: stored_template_version(&self.actions, *routine_id),
            ignored: self.ignored.lock().unwrap().get(routine_id).copied(),
        })
    }

    async fn ignore_version(&self, routine_id: &Uuid, version: i64) -> Result<()> {
        let mut ignored = self.ignored.lock().unwrap();
        let stored = ignored.entry(*routine_id).or_insert(version);
        *stored = (*stored).max(version);
        Ok(())
    }
}

/// Every template update published, as the notification adapter is told.
#[derive(Default)]
pub(crate) struct RecordedUpdates(Mutex<Vec<TemplateUpdated>>);

impl TemplateUpdateObserver for RecordedUpdates {
    fn template_updated(&self, update: TemplateUpdated) {
        self.0.lock().unwrap().push(update);
    }
}

impl RecordedUpdates {
    fn take(&self) -> Vec<TemplateUpdated> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

pub(crate) type Templates =
    RoutineTemplateServiceImpl<TestService, FakeTemplates, FakeFeatureFlags>;

fn templates(actions: &Arc<TestService>) -> Templates {
    templates_with_updates(actions).0
}

fn templates_with_updates(actions: &Arc<TestService>) -> (Templates, Arc<RecordedUpdates>) {
    templates_for(actions, &[user(), other_user(), third_user()])
}

/// Templates over `actions`, with sharing on for `viewers` only.
pub(crate) fn templates_for(
    actions: &Arc<TestService>,
    viewers: &[MacroUserIdStr<'static>],
) -> (Templates, Arc<RecordedUpdates>) {
    let mut flags = FakeFeatureFlags::default();
    for viewer in viewers {
        flags.set(
            viewer.clone(),
            Ok(FlagSnapshot::new([(
                ROUTINE_SHARING_FLAG.to_owned(),
                FlagValue::Boolean(true),
            )])),
        );
    }
    let updates = Arc::new(RecordedUpdates::default());
    let templates = RoutineTemplateServiceImpl::new(
        Arc::clone(actions),
        Arc::new(FakeTemplates {
            actions: Arc::clone(actions),
            templates: Mutex::default(),
            history: Mutex::default(),
            ignored: Mutex::default(),
        }),
        Some(flags),
    )
    .with_update_observer(Arc::clone(&updates) as Arc<dyn TemplateUpdateObserver>);
    (templates, updates)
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

fn third_user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|bystander@macro.com".to_owned()).unwrap()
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
        icon: Some(model_entity::AppearanceIcon::Emoji {
            value: "🌿".into()
        }),
        color: Some(model_entity::AppearanceColor::Green),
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
            None,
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
        crate::domain::event_runs::ConfigurationRevision::INITIAL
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
            crate::domain::models::RunCaller {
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
            None,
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
                None,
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
                    None,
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
                None,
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
impl crate::domain::ports::OwnerInboxes for PublisherInbox {
    async fn among(
        &self,
        owner: &MacroUserIdStr<'_>,
        inboxes: &[Uuid],
    ) -> std::result::Result<Vec<Uuid>, crate::domain::ports::OwnerInboxesError> {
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
                trigger: shared.trigger,
                ..configuration(true)
            },
            None,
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

fn described(description: &str) -> ShareRoutineTemplate {
    ShareRoutineTemplate {
        description: description.into(),
        ..share_input()
    }
}

async fn activate(templates: &Templates, by: MacroUserIdStr<'static>, template: Uuid) -> Uuid {
    templates
        .activate_template(
            &CreationPrincipal::User(by),
            template,
            configuration(false),
            None,
            Requester::Person,
        )
        .await
        .unwrap()
        .id
        .unwrap()
}

/// The activator's routine as an edit, renamed.
fn renamed(name: &str) -> ActionConfigurationUpdate {
    let config = configuration(false);
    ActionConfigurationUpdate {
        name: name.into(),
        trigger: config.trigger,
        kind: config.kind,
        task: config.task,
        enabled: None,
        run_visibility: None,
        description: Some("Taken from the update".into()),
        appearance: None,
    }
}

fn assert_not_found(error: anyhow::Error) {
    assert!(
        matches!(
            error.downcast_ref::<ActionPolicyError>(),
            Some(ActionPolicyError::NotFound)
        ),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_changed_republish_tells_only_the_owners_of_routines_derived_from_it() {
    let actions = service(false);
    let (templates, updates) = templates_with_updates(&actions);
    let id = create_routine(&actions).await;
    let other_template = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    templates
        .share_template(owner_receipt(user(), other_template), share_input())
        .await
        .unwrap();
    assert!(updates.take().is_empty(), "a first share is not an update");
    let first = activate(&templates, other_user(), id).await;
    let second = activate(&templates, third_user(), id).await;
    activate(&templates, third_user(), other_template).await;
    create_routine(&actions).await;

    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    let mut looks = share_input();
    looks.variables = vec![];
    templates
        .share_template(owner_receipt(user(), id), looks)
        .await
        .unwrap();
    assert!(
        updates.take().is_empty(),
        "an identical or variables-only republish keeps the version"
    );

    let shared = templates
        .share_template(owner_receipt(user(), id), described("Now weekly"))
        .await
        .unwrap();
    assert_eq!(shared.version, 2);
    assert_eq!(
        updates.take(),
        vec![TemplateUpdated {
            template_id: id,
            template_name: "routine".into(),
            version: 2,
            routines: vec![
                DerivedRoutine {
                    id: first,
                    name: "routine".into(),
                    owner: Owner::User(other_user()),
                },
                DerivedRoutine {
                    id: second,
                    name: "routine".into(),
                    owner: Owner::User(third_user()),
                },
            ],
        }]
    );
}

#[tokio::test]
async fn a_changed_republish_with_no_derived_routines_tells_no_one() {
    let actions = service(false);
    let (templates, updates) = templates_with_updates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), share_input())
        .await
        .unwrap();
    templates
        .share_template(owner_receipt(user(), id), described("Now weekly"))
        .await
        .unwrap();
    assert!(updates.take().is_empty());
}

#[tokio::test]
async fn activation_records_the_version_and_accepting_updates_the_same_routine() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(2),
            ignored: None,
        }
    );
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none(),
        "activated from the current version"
    );

    templates
        .share_template(owner_receipt(user(), id), described("Third"))
        .await
        .unwrap();
    templates
        .share_template(owner_receipt(user(), id), described("Fourth"))
        .await
        .unwrap();
    let update = templates
        .template_update(owner_receipt(other_user(), copy))
        .await
        .unwrap()
        .expect("two versions newer");
    assert_eq!(update.template.version, 4);
    assert_eq!(update.template.description, "Fourth");
    assert_eq!(update.accepted_version, Some(2));
    assert_eq!(update.ignored_version, None);
    let previous = update.previous.expect("the version it took was kept");
    assert_eq!(previous.version, 2);
    assert_eq!(previous.description, "Second");

    let routines_before = stored_actions(&actions).len();
    let accepted = templates
        .accept_template_update(
            owner_receipt(other_user(), copy),
            AcceptTemplateUpdate {
                version: 4,
                routine: renamed("My weekly routine"),
            },
            Requester::Person,
        )
        .await
        .unwrap();
    assert_eq!(accepted.id, Some(copy));
    assert_eq!(accepted.name, "My weekly routine");
    assert_eq!(accepted.description, "Taken from the update");
    assert_eq!(accepted.template_id, Some(id));
    assert_eq!(
        stored_actions(&actions).len(),
        routines_before,
        "no new routine"
    );
    let stored = actions
        .get_action(&owner_receipt(other_user(), copy))
        .await
        .unwrap();
    assert_eq!(stored.name, "My weekly routine");
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(4),
            ignored: None,
        }
    );
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn activation_creates_no_routine_when_its_version_cannot_be_recorded() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let routines_before = stored_actions(&actions).len();
    refuse_template_versions(&actions);

    let error = templates
        .activate_template(
            &CreationPrincipal::User(other_user()),
            id,
            configuration(false),
            None,
            Requester::Person,
        )
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "the template version could not be written"
    );
    assert_eq!(stored_actions(&actions).len(), routines_before);
}

#[tokio::test]
async fn accepting_an_update_saves_nothing_when_its_version_cannot_be_recorded() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    let before = actions
        .get_action(&owner_receipt(other_user(), copy))
        .await
        .unwrap();
    refuse_template_versions(&actions);

    let error = templates
        .accept_template_update(
            owner_receipt(other_user(), copy),
            AcceptTemplateUpdate {
                version: 2,
                routine: renamed("My weekly routine"),
            },
            Requester::Person,
        )
        .await
        .unwrap_err();

    assert_eq!(
        error.to_string(),
        "the template version could not be written"
    );
    let after = actions
        .get_action(&owner_receipt(other_user(), copy))
        .await
        .unwrap();
    assert_eq!(after.name, before.name);
    assert_eq!(after.description, before.description);
    assert_eq!(after.configuration_revision, before.configuration_revision);
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(1),
            ignored: None,
        }
    );
    assert_eq!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .expect("still offered")
            .template
            .version,
        2
    );
}

#[tokio::test]
async fn accepting_an_update_that_changes_nothing_records_only_the_version() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    let before = actions
        .get_action(&owner_receipt(other_user(), copy))
        .await
        .unwrap();
    let config = configuration(false);

    let accepted = templates
        .accept_template_update(
            owner_receipt(other_user(), copy),
            AcceptTemplateUpdate {
                version: 2,
                routine: ActionConfigurationUpdate {
                    name: config.name,
                    trigger: config.trigger,
                    kind: config.kind,
                    task: config.task,
                    enabled: None,
                    run_visibility: None,
                    description: None,
                    appearance: None,
                },
            },
            Requester::Person,
        )
        .await
        .unwrap();

    assert_eq!(
        accepted.configuration_revision,
        before.configuration_revision
    );
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(2),
            ignored: None,
        }
    );
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn activation_records_the_version_the_routine_was_made_from() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    // The author shares a new version while someone has the first open.
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    let copy = templates
        .activate_template(
            &CreationPrincipal::User(other_user()),
            id,
            configuration(false),
            Some(1),
            Requester::Person,
        )
        .await
        .unwrap()
        .id
        .unwrap();
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(1),
            ignored: None,
        }
    );
    let update = templates
        .template_update(owner_receipt(other_user(), copy))
        .await
        .unwrap()
        .expect("the version shared while it was open is offered");
    assert_eq!(update.template.version, 2);
    assert_eq!(update.accepted_version, Some(1));

    // A version the template doesn't have creates nothing.
    let routines_before = stored_actions(&actions).len();
    for version in [0, 3] {
        let error = templates
            .activate_template(
                &CreationPrincipal::User(other_user()),
                id,
                configuration(false),
                Some(version),
                Requester::Person,
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<TemplateInputError>(),
            Some(&TemplateInputError::UnknownVersion)
        );
    }
    assert_eq!(stored_actions(&actions).len(), routines_before);
}

#[tokio::test]
async fn an_invalid_accepted_routine_records_nothing() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();

    let mut invalid = renamed("x");
    invalid.description = Some("a".repeat(MAX_DESCRIPTION_CHARS + 1));
    templates
        .accept_template_update(
            owner_receipt(other_user(), copy),
            AcceptTemplateUpdate {
                version: 2,
                routine: invalid,
            },
            Requester::Person,
        )
        .await
        .unwrap_err();

    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(1),
            ignored: None,
        }
    );
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn ignoring_hides_an_update_until_the_next_version() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_some()
    );

    templates
        .ignore_template_update(
            owner_receipt(other_user(), copy),
            IgnoreTemplateUpdate { version: 2 },
        )
        .await
        .unwrap();
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none()
    );
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none(),
        "an unchanged republish is no new version"
    );

    templates
        .share_template(owner_receipt(user(), id), described("Third"))
        .await
        .unwrap();
    let update = templates
        .template_update(owner_receipt(other_user(), copy))
        .await
        .unwrap()
        .expect("a newer version shows again");
    assert_eq!(update.template.version, 3);
    assert_eq!(update.accepted_version, Some(1));
    assert_eq!(update.ignored_version, Some(2));
    assert_eq!(update.previous.unwrap().description, "First");
}

#[tokio::test]
async fn versions_outside_the_template_are_refused() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;

    for version in [0, 2] {
        let error = templates
            .ignore_template_update(
                owner_receipt(other_user(), copy),
                IgnoreTemplateUpdate { version },
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<TemplateInputError>(),
            Some(&TemplateInputError::UnknownVersion)
        );
        let error = templates
            .accept_template_update(
                owner_receipt(other_user(), copy),
                AcceptTemplateUpdate {
                    version,
                    routine: renamed("x"),
                },
                Requester::Person,
            )
            .await
            .unwrap_err();
        assert_eq!(
            error.downcast_ref::<TemplateInputError>(),
            Some(&TemplateInputError::UnknownVersion)
        );
    }
    let stored = actions
        .get_action(&owner_receipt(other_user(), copy))
        .await
        .unwrap();
    assert_eq!(stored.name, "routine");
}

#[tokio::test]
async fn an_unshared_template_or_a_plain_routine_has_no_update() {
    let actions = service(false);
    let templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();
    templates
        .unshare_template(owner_receipt(user(), id))
        .await
        .unwrap();

    for routine in [(other_user(), copy), (user(), id)] {
        assert!(
            templates
                .template_update(owner_receipt(routine.0.clone(), routine.1))
                .await
                .unwrap()
                .is_none()
        );
        assert_not_found(
            templates
                .ignore_template_update(
                    owner_receipt(routine.0.clone(), routine.1),
                    IgnoreTemplateUpdate { version: 1 },
                )
                .await
                .unwrap_err(),
        );
        assert_not_found(
            templates
                .accept_template_update(
                    owner_receipt(routine.0, routine.1),
                    AcceptTemplateUpdate {
                        version: 1,
                        routine: renamed("x"),
                    },
                    Requester::Person,
                )
                .await
                .unwrap_err(),
        );
    }
}

#[tokio::test]
async fn template_updates_need_the_flag_and_the_routines_owner() {
    let actions = service(false);
    let mut templates = templates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    templates
        .share_template(owner_receipt(user(), id), described("Second"))
        .await
        .unwrap();

    // Not the routine's owner: the template's author included.
    for stranger in [user(), third_user()] {
        assert_not_found(
            templates
                .template_update(owner_receipt(stranger.clone(), copy))
                .await
                .unwrap_err(),
        );
        assert_not_found(
            templates
                .ignore_template_update(
                    owner_receipt(stranger.clone(), copy),
                    IgnoreTemplateUpdate { version: 2 },
                )
                .await
                .unwrap_err(),
        );
        assert_not_found(
            templates
                .accept_template_update(
                    owner_receipt(stranger, copy),
                    AcceptTemplateUpdate {
                        version: 2,
                        routine: renamed("x"),
                    },
                    Requester::Person,
                )
                .await
                .unwrap_err(),
        );
    }

    templates
        .flags
        .as_mut()
        .unwrap()
        .set(other_user(), Ok(FlagSnapshot::default()));
    assert_not_found(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap_err(),
    );
    assert_not_found(
        templates
            .ignore_template_update(
                owner_receipt(other_user(), copy),
                IgnoreTemplateUpdate { version: 2 },
            )
            .await
            .unwrap_err(),
    );
    assert_not_found(
        templates
            .accept_template_update(
                owner_receipt(other_user(), copy),
                AcceptTemplateUpdate {
                    version: 2,
                    routine: renamed("x"),
                },
                Requester::Person,
            )
            .await
            .unwrap_err(),
    );
    assert_eq!(
        templates.templates.template_versions(&copy).await.unwrap(),
        TemplateVersions {
            accepted: Some(1),
            ignored: None,
        }
    );
}

#[tokio::test]
async fn sharing_again_continues_the_versions_a_derived_routine_took() {
    let actions = service(false);
    let (templates, updates) = templates_with_updates(&actions);
    let id = create_routine(&actions).await;
    templates
        .share_template(owner_receipt(user(), id), described("First"))
        .await
        .unwrap();
    let copy = activate(&templates, other_user(), id).await;
    for description in ["Second", "Third"] {
        templates
            .share_template(owner_receipt(user(), id), described(description))
            .await
            .unwrap();
    }
    templates
        .accept_template_update(
            owner_receipt(other_user(), copy),
            AcceptTemplateUpdate {
                version: 3,
                routine: renamed("Mine"),
            },
            Requester::Person,
        )
        .await
        .unwrap();
    updates.take();

    templates
        .unshare_template(owner_receipt(user(), id))
        .await
        .unwrap();
    let unchanged = templates
        .share_template(owner_receipt(user(), id), described("Third"))
        .await
        .unwrap();
    assert_eq!(unchanged.version, 3, "the same snapshot keeps its version");
    assert!(updates.take().is_empty());
    assert!(
        templates
            .template_update(owner_receipt(other_user(), copy))
            .await
            .unwrap()
            .is_none()
    );

    templates
        .unshare_template(owner_receipt(user(), id))
        .await
        .unwrap();
    let changed = templates
        .share_template(owner_receipt(user(), id), described("Fourth"))
        .await
        .unwrap();
    assert_eq!(changed.version, 4);
    let told = updates.take();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].version, 4);
    assert_eq!(told[0].routines.len(), 1);
    assert_eq!(told[0].routines[0].id, copy);
    let update = templates
        .template_update(owner_receipt(other_user(), copy))
        .await
        .unwrap()
        .expect("the version after the one it took");
    assert_eq!(update.template.version, 4);
    assert_eq!(update.accepted_version, Some(3));
    assert_eq!(update.previous.unwrap().description, "Third");
}
