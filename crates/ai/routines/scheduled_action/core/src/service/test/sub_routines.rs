use super::*;
use crate::ports::RequestSessions;

const PARENT_RUN: &str = "0199a000-0000-7000-8000-000000000001";
const CHILD_RUN: &str = "0199a000-0000-7000-8000-000000000002";
const LATER_RUN: &str = "0199a000-0000-7000-8000-000000000004";
const CORRELATION: &str = "0199a000-0000-7000-8000-000000000003";

fn id(text: &str) -> Uuid {
    text.parse().unwrap()
}

/// `routine` has a run in progress whose id is `run`.
fn start_run(service: &TestService, routine: &ScheduledAction, run: &str) {
    service.repo.running.lock().unwrap().push(RunningRun {
        routine_id: routine.id.unwrap(),
        parent_id: routine.parent_id(),
        owner: routine.owner.clone(),
        run_id: id(run),
    });
}

fn from_code(routine: &ScheduledAction) -> RunCaller {
    RunCaller {
        cascade: None,
        routine: routine.id,
        correlation: None,
        requester: Requester::Program,
    }
}

async fn create(
    service: &TestService,
    name: &str,
    caller: RunCaller,
    key: Option<&str>,
) -> Result<SavedAction> {
    let input = ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: name.into(),
        ..configuration(false)
    };
    let key = key.map(|key| SubRoutineKey::new(key).unwrap());
    service
        .create_action_from(&user_principal(), input, caller, key)
        .await
}

async fn top_level(service: &TestService, name: &str) -> ScheduledAction {
    create(
        service,
        name,
        RunCaller {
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
}

async fn names(service: &TestService, scope: ListScope) -> Vec<String> {
    let listed = service.get_actions(user(), true, scope).await.unwrap();
    listed
        .into_iter()
        .map(|listed| listed.action.name)
        .collect()
}

fn stored(service: &TestService, id: Uuid) -> ScheduledAction {
    stored_actions(service)
        .into_iter()
        .find(|action| action.id == Some(id))
        .unwrap()
}

#[tokio::test]
async fn a_routine_a_run_creates_follows_the_running_routines_top_level_parent() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);

    let child = create(&service, "child", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();
    let link = child.sub_routine.clone().unwrap();
    assert_eq!(link.parent_id, parent.id.unwrap());
    assert_eq!(link.created_by_run_id, id(PARENT_RUN));

    // A sub-routine's own run creates a sibling, not a third level.
    start_run(&service, &child, CHILD_RUN);
    let grandchild = create(&service, "grandchild", from_code(&child), None)
        .await
        .unwrap()
        .into_action();
    let link = grandchild.sub_routine.unwrap();
    assert_eq!(link.parent_id, parent.id.unwrap());
    assert_eq!(link.created_by_run_id, id(CHILD_RUN));

    assert_eq!(names(&service, ListScope::TopLevel).await, ["parent"]);
    assert_eq!(
        names(&service, ListScope::ChildrenOf(parent.id.unwrap())).await,
        ["child", "grandchild"]
    );
    assert_eq!(
        names(&service, ListScope::WithChildren).await,
        ["parent", "child", "grandchild"]
    );
}

#[tokio::test]
async fn a_routine_whose_run_is_over_creates_top_level_routines() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;

    // The credential still names the routine, but nothing is running.
    let created = create(&service, "later", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();

    assert_eq!(created.sub_routine, None);
}

struct OneSession(Uuid, Uuid);

#[async_trait::async_trait]
impl RequestSessions for OneSession {
    async fn session_of(&self, correlation: Uuid) -> Result<Option<Uuid>> {
        Ok((correlation == self.0).then_some(self.1))
    }
}

#[tokio::test]
async fn an_agent_steps_session_creates_its_runs_sub_routines() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    // A run's id is the id of the session its agent step opens.
    let service = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(false)))
    .with_run_sessions(Arc::new(OneSession(id(CORRELATION), id(PARENT_RUN))));
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);

    let from_session = RunCaller {
        cascade: None,
        routine: None,
        correlation: Some(id(CORRELATION)),
        requester: Requester::Program,
    };
    let child = create(&service, "child", from_session, None)
        .await
        .unwrap()
        .into_action();
    assert_eq!(child.parent_id(), parent.id);

    // Another session of the same person is not the run's.
    let elsewhere = RunCaller {
        cascade: None,
        routine: None,
        correlation: Some(id(CHILD_RUN)),
        requester: Requester::Program,
    };
    let own = create(&service, "own", elsewhere, None)
        .await
        .unwrap()
        .into_action();
    assert_eq!(own.sub_routine, None);
}

#[tokio::test]
async fn the_same_key_updates_the_sub_routine_instead_of_adding_another() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);

    let first = create(&service, "follow up", from_code(&parent), Some("task-1"))
        .await
        .unwrap();
    let second = create(
        &service,
        "follow up, renamed",
        from_code(&parent),
        Some("task-1"),
    )
    .await
    .unwrap();
    let other = create(&service, "another", from_code(&parent), Some("task-2"))
        .await
        .unwrap();

    assert!(matches!(first, SavedAction::Created(_)));
    assert!(matches!(other, SavedAction::Created(_)));
    let SavedAction::Updated(updated) = second else {
        panic!("the second create under one key must update");
    };
    assert_eq!(updated.id, first.into_action().id);
    assert_eq!(
        names(&service, ListScope::ChildrenOf(parent.id.unwrap())).await,
        ["follow up, renamed", "another"]
    );
}

#[tokio::test]
async fn a_run_creating_a_sub_routine_that_holds_a_nul_is_told_where_it_is() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let existing = create(&service, "Digest 1", from_code(&parent), Some("digest-1"))
        .await
        .unwrap()
        .into_action();
    // The source a run's code built, where an escape became U+0000 itself.
    let input = ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "Digest 1".into(),
        task: json!({ "steps": [{
            "type": "code",
            "title": "Post the digest",
            "source": "const clean = (s: string) => s.replace(/[\u{0}-\\u001f]/g, '');",
        }] }),
        ..configuration(false)
    };

    for key in [None, Some("digest-1")] {
        let refused = service
            .create_action_from(
                &user_principal(),
                input.clone(),
                from_code(&parent),
                key.map(|key| SubRoutineKey::new(key).unwrap()),
            )
            .await;
        assert_policy(
            refused,
            ActionPolicyError::NulCharacter("the code of step 1".into()),
        );
    }
    // Nothing new, and the keyed one as it was.
    assert_eq!(stored_actions(&service).len(), 2);
    assert_eq!(stored(&service, existing.id.unwrap()).task, existing.task);
    assert!(matches!(
        SubRoutineKey::new("digest-\u{0}1"),
        Err(ActionPolicyError::NulCharacter(_))
    ));
}

#[tokio::test]
async fn a_key_outside_a_routines_run_is_refused() {
    let service = service(false);

    let refused = create(
        &service,
        "keyed",
        RunCaller {
            cascade: None,
            routine: None,
            correlation: None,
            requester: Requester::Person,
        },
        Some("task-1"),
    )
    .await;

    assert_policy(refused, ActionPolicyError::KeyOutsideRun);
    assert!(stored_actions(&service).is_empty());
}

#[tokio::test]
async fn sub_routines_pause_with_their_parent_and_only_those_resume_with_it() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let follows = create(&service, "follows", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();
    let off_by_hand = create(&service, "off by hand", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();
    service
        .set_enabled(
            edit_receipt(off_by_hand.id.unwrap()),
            false,
            Requester::Person,
        )
        .await
        .unwrap();

    service
        .set_enabled(edit_receipt(parent.id.unwrap()), false, Requester::Person)
        .await
        .unwrap();
    let paused = stored(&service, follows.id.unwrap());
    assert!(!paused.enabled);
    assert!(paused.sub_routine.unwrap().paused_by_parent);
    assert!(
        !stored(&service, off_by_hand.id.unwrap())
            .sub_routine
            .unwrap()
            .paused_by_parent
    );

    // An edit while it is off keeps it following its parent.
    let mut renamed = update(configuration(false));
    renamed.name = "follows, renamed".into();
    renamed.enabled = None;
    service
        .update_action(
            edit_receipt(follows.id.unwrap()),
            renamed,
            Requester::Person,
        )
        .await
        .unwrap();

    service
        .set_enabled(edit_receipt(parent.id.unwrap()), true, Requester::Person)
        .await
        .unwrap();
    let resumed = stored(&service, follows.id.unwrap());
    assert!(resumed.enabled);
    assert!(!resumed.sub_routine.unwrap().paused_by_parent);
    assert!(!stored(&service, off_by_hand.id.unwrap()).enabled);
}

#[tokio::test]
async fn a_run_of_a_paused_routine_creates_sub_routines_that_wait_for_it() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    service
        .set_enabled(edit_receipt(parent.id.unwrap()), false, Requester::Person)
        .await
        .unwrap();
    // Its owner ran it by hand while it was off.
    start_run(&service, &parent, PARENT_RUN);

    let child = create(&service, "child", from_code(&parent), Some("task-1"))
        .await
        .unwrap()
        .into_action();
    assert!(!child.enabled);
    // Creating it again under its key updates it, still off with its parent.
    let again = create(
        &service,
        "child, renamed",
        from_code(&parent),
        Some("task-1"),
    )
    .await
    .unwrap()
    .into_action();
    assert_eq!(again.id, child.id);
    assert!(!again.enabled);
    assert!(again.sub_routine.unwrap().paused_by_parent);

    service
        .set_enabled(edit_receipt(parent.id.unwrap()), true, Requester::Person)
        .await
        .unwrap();
    assert!(stored(&service, child.id.unwrap()).enabled);
}

#[tokio::test]
async fn deleting_a_routine_deletes_its_sub_routines_but_not_one_kept_as_the_owners() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    create(&service, "child", from_code(&parent), Some("kept-key"))
        .await
        .unwrap();
    let kept = create(&service, "kept", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();

    let detached = service
        .detach_action(edit_receipt(kept.id.unwrap()))
        .await
        .unwrap();
    assert_eq!(detached.sub_routine, None);
    assert_eq!(
        names(&service, ListScope::TopLevel).await,
        ["parent", "kept"]
    );
    // It is top-level now, so there is nothing left to detach.
    assert_policy(
        service.detach_action(edit_receipt(kept.id.unwrap())).await,
        ActionPolicyError::NotSubRoutine,
    );

    service
        .delete_action(owner_receipt(parent.id.unwrap()))
        .await
        .unwrap();
    assert_eq!(names(&service, ListScope::WithChildren).await, ["kept"]);
}

#[tokio::test]
async fn a_routines_history_names_what_each_run_created() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let child = create(&service, "child", from_code(&parent), None)
        .await
        .unwrap()
        .into_action();
    let run = |run: &str, at: i64| ActionExecutionRecord {
        id: Some(id(run)),
        action_id: parent.id.unwrap(),
        resource_id: None,
        start_time: at_time(at),
        end_time: at_time(at),
        is_success: true,
        result: serde_json::Value::Null,
        created_at: at_time(at),
    };
    *service.repo.records.lock().unwrap() = vec![run(PARENT_RUN, 1), run(CHILD_RUN, 2)];

    let history = service
        .get_execution_records(view_receipt(parent.id.unwrap()))
        .await
        .unwrap();

    let created: Vec<(Uuid, Vec<Uuid>)> = history
        .into_iter()
        .map(|run| {
            let created = run.created.into_iter().map(|routine| routine.id).collect();
            (run.record.id.unwrap(), created)
        })
        .collect();
    assert_eq!(
        created,
        [
            (id(PARENT_RUN), vec![child.id.unwrap()]),
            (id(CHILD_RUN), vec![]),
        ]
    );
}

fn at_time(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
}

#[tokio::test]
async fn a_parents_list_holds_every_trigger_type_without_asking_for_events() {
    let service = service(true);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let on_events = ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "on events".into(),
        ..configuration(true)
    };
    service
        .create_action_from(&user_principal(), on_events, from_code(&parent), None)
        .await
        .unwrap();

    let children = service
        .get_actions(user(), false, ListScope::ChildrenOf(parent.id.unwrap()))
        .await
        .unwrap();
    let with_children = service
        .get_actions(user(), false, ListScope::WithChildren)
        .await
        .unwrap();

    assert_eq!(children.len(), 1);
    assert_eq!(with_children.len(), 2);
}

#[tokio::test]
async fn a_keyed_create_under_a_paused_parent_marks_a_sub_routine_that_was_off_by_hand() {
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let child = create(&service, "child", from_code(&parent), Some("task-1"))
        .await
        .unwrap()
        .into_action();
    service
        .set_enabled(edit_receipt(child.id.unwrap()), false, Requester::Person)
        .await
        .unwrap();
    service
        .set_enabled(edit_receipt(parent.id.unwrap()), false, Requester::Person)
        .await
        .unwrap();

    // The run asks for it on again, unchanged, while its parent is off.
    create(&service, "child", from_code(&parent), Some("task-1"))
        .await
        .unwrap();
    let held = stored(&service, child.id.unwrap());
    assert!(!held.enabled);
    assert!(held.sub_routine.unwrap().paused_by_parent);

    service
        .set_enabled(edit_receipt(parent.id.unwrap()), true, Requester::Person)
        .await
        .unwrap();
    assert!(stored(&service, child.id.unwrap()).enabled);
}

#[tokio::test]
async fn a_repeated_key_keeps_its_sub_routines_look_and_refuses_an_unknown_icon() {
    use entity_kind::{AppearanceColor, AppearanceIcon, EntityAppearance, macro_icon_names};
    let look = |name: &str| EntityAppearance {
        icon: Some(AppearanceIcon::Macro { name: name.into() }),
        color: Some(AppearanceColor::Teal),
    };
    let keyed = |appearance: EntityAppearance| ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "follow up".into(),
        appearance: Some(appearance),
        ..configuration(false)
    };
    let key = || Some(SubRoutineKey::new("task-1").unwrap());
    let service = service(false);
    let parent = top_level(&service, "parent").await;
    start_run(&service, &parent, PARENT_RUN);
    let first = look(macro_icon_names()[0]);
    let created = service
        .create_action_from(
            &user_principal(),
            keyed(first.clone()),
            from_code(&parent),
            key(),
        )
        .await
        .unwrap()
        .into_action();
    assert_eq!(created.appearance, first);

    let refused = service
        .create_action_from(
            &user_principal(),
            keyed(look("not-an-icon")),
            from_code(&parent),
            key(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(refused.contains("not-an-icon"), "{refused}");

    let again = service
        .create_action_from(
            &user_principal(),
            keyed(look(macro_icon_names()[1])),
            from_code(&parent),
            key(),
        )
        .await
        .unwrap();
    assert!(matches!(again, SavedAction::Updated(_)));
    assert_eq!(stored(&service, created.id.unwrap()).appearance, first);
}

/// A scheduler that type-checks code, counting the checks.
fn checking_service(
    checker: Arc<crate::code_check::test::Checker>,
) -> (impl ScheduledActionService, Arc<FakeRepo>) {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let service = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(false)))
    .with_code(checker, Arc::new(crate::code_upgrade::NoCodeUpgrades));
    (service, repo)
}

/// `routine` has a run in progress whose id is `run`, in `repo`.
fn start_run_in(repo: &FakeRepo, routine: &ScheduledAction, run: &str) {
    repo.running.lock().unwrap().push(RunningRun {
        routine_id: routine.id.unwrap(),
        parent_id: routine.parent_id(),
        owner: routine.owner.clone(),
        run_id: id(run),
    });
}

fn stored_in(repo: &FakeRepo, id: Uuid) -> ScheduledAction {
    repo.actions
        .lock()
        .unwrap()
        .iter()
        .find(|action| action.id == Some(id))
        .cloned()
        .unwrap()
}

fn check_replies() -> serde_json::Value {
    json!({
        "id": "check_replies",
        "name": "Check for replies",
        "description": "Nudges the sender when nobody answered.",
        "appearance": { "icon": { "kind": "macro", "name": "envelope-simple" }, "color": "blue" },
        "trigger": { "type": "once", "after_minutes": 60 },
        "inputs": [{ "name": "threadId", "type": "text" }],
        "steps": [
            {
                "type": "code",
                "title": "Look for replies",
                "source": "export async function main({ inputs, knobs }: StepContext) { return { thread: inputs.threadId, label: knobs.label }; }",
                "knobs": [{ "type": "text", "name": "label", "label": "Label", "value": "Waiting" }],
            },
        ],
    })
}

fn defining(sub_routines: serde_json::Value) -> ActionConfiguration {
    ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "Watch threads".into(),
        task: json!({
            "steps": [{
                "type": "code",
                "title": "Watch",
                "source": "export async function main({ subRoutines }: StepContext) { await subRoutines.check_replies.spawn({ inputs: { threadId: 't' } }); }",
            }],
            "sub_routines": sub_routines,
        }),
        ..configuration(false)
    }
}

fn spawn_request(value: serde_json::Value) -> SpawnSubRoutine {
    serde_json::from_value(value).unwrap()
}

#[tokio::test]
async fn a_run_spawns_its_routines_sub_routine_from_the_definition_without_checking_it_again() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(Arc::clone(&checker));
    let parent = service
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();
    assert_eq!(checker.checked.lock().unwrap().len(), 1);
    start_run_in(&repo, &parent, PARENT_RUN);

    let before = chrono::SubsecRound::trunc_subsecs(chrono::Utc::now(), 0);
    let spawned = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let after = chrono::Utc::now();
    let SavedAction::Created(child) = spawned else {
        panic!("the first spawn creates");
    };
    // The parent's check stands for the copy of its definition.
    assert_eq!(checker.checked.lock().unwrap().len(), 1);
    assert_eq!(child.parent_id(), parent.id);
    assert_eq!(child.name, "Check for replies");
    assert_eq!(child.description, "Nudges the sender when nobody answered.");
    assert_eq!(
        serde_json::to_value(&child.appearance).unwrap(),
        check_replies()["appearance"]
    );
    // An hour after the spawn, however long the run took to get there.
    let ActionTrigger::Once { at: first_at } = child.trigger else {
        panic!("a once definition spawns a once routine");
    };
    let hour = chrono::Duration::minutes(60);
    assert!(first_at >= before + hour && first_at <= after + hour);
    let task = &child.task;
    assert_eq!(
        task["inputs"],
        json!([{ "name": "threadId", "type": "text", "value": "t1" }])
    );
    assert_eq!(task["steps"][0]["id"], "look_for_replies");
    assert_eq!(task["sdk"], parent.task["sdk"]);
    assert!(task.get("sub_routines").is_none());

    // The step spawning again in the same run (a retry) asks for the same
    // firing, which a sub-routine that already ran has used up.
    let retried = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let SavedAction::Updated(retried) = retried else {
        panic!("the same key updates");
    };
    assert_eq!(retried.trigger, ActionTrigger::Once { at: first_at });

    // Spawning for the same thread again updates it, at the time given.
    let at = "2026-12-03T09:00:00Z";
    let again = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1", "at": at, "name": "Check t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let SavedAction::Updated(updated) = again else {
        panic!("the same key updates");
    };
    assert_eq!(updated.id, child.id);
    assert_eq!(updated.name, "Check t1");
    assert_eq!(
        updated.trigger,
        ActionTrigger::Once {
            at: at.parse().unwrap()
        }
    );
    assert_eq!(checker.checked.lock().unwrap().len(), 1);

    // A later run's spawn under the key is timed from that spawn, and
    // records that run.
    repo.running.lock().unwrap().clear();
    start_run_in(&repo, &parent, LATER_RUN);
    let before = chrono::SubsecRound::trunc_subsecs(chrono::Utc::now(), 0);
    let later = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let SavedAction::Updated(later) = later else {
        panic!("the same key updates");
    };
    let after = chrono::Utc::now();
    let ActionTrigger::Once { at: later_at } = later.trigger else {
        panic!("a once definition spawns a once routine");
    };
    assert!(later_at >= before + hour && later_at <= after + hour);
    assert_eq!(
        later.sub_routine.as_ref().unwrap().created_by_run_id,
        id(LATER_RUN)
    );
    // and that run's retry keeps the firing it gave, not the first run's.
    let later_retry = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let SavedAction::Updated(later_retry) = later_retry else {
        panic!("the same key updates");
    };
    assert_eq!(later_retry.trigger, later.trigger);

    // An edit that leaves the inputs out (the SDK's update) keeps them.
    let bound = json!([{ "name": "threadId", "type": "text", "value": "t1" }]);
    let mut renamed = update(ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "Renamed".into(),
        task: json!({ "steps": stored_in(&repo, child.id.unwrap()).task["steps"] }),
        ..configuration(false)
    });
    renamed.enabled = None;
    service
        .update_action(edit_receipt(child.id.unwrap()), renamed, Requester::Person)
        .await
        .unwrap();
    assert_eq!(stored_in(&repo, child.id.unwrap()).task["inputs"], bound);

    // Once the definition declares no inputs, a keyed spawn clears the old
    // ones instead of being refused for leaving them out.
    let mut plain = check_replies();
    plain["inputs"] = json!([]);
    plain["steps"][0]["source"] = json!(
        "export async function main({ knobs }: StepContext) { return { label: knobs.label }; }"
    );
    let mut redefined = update(defining(json!([plain])));
    redefined.enabled = None;
    service
        .update_action(
            edit_receipt(parent.id.unwrap()),
            redefined,
            Requester::Person,
        )
        .await
        .unwrap();
    let cleared = service
        .spawn_sub_routine(
            &user_principal(),
            spawn_request(json!({ "subRoutine": "check_replies", "key": "t1" })),
            from_code(&parent),
        )
        .await
        .unwrap();
    let SavedAction::Updated(cleared) = cleared else {
        panic!("the same key updates");
    };
    assert!(cleared.task.get("inputs").is_none());
}

#[tokio::test]
async fn a_later_run_respawning_an_unchanged_sub_routine_is_recorded_as_its_spawner() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let mut daily = check_replies();
    daily["trigger"] = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let parent = service
        .create_action(&user_principal(), defining(json!([daily])))
        .await
        .unwrap();
    let spawn = || {
        spawn_request(
            json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" }),
        )
    };
    start_run_in(&repo, &parent, PARENT_RUN);
    let SavedAction::Created(child) = service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("the first spawn creates");
    };
    let revision = child.configuration_revision;

    // The later run asks for exactly what is there: no new revision, but the
    // child now belongs to that run.
    repo.running.lock().unwrap().clear();
    start_run_in(&repo, &parent, LATER_RUN);
    service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap();
    let stored = stored_in(&repo, child.id.unwrap());
    assert_eq!(stored.configuration_revision, revision);
    assert_eq!(
        stored.sub_routine.as_ref().unwrap().created_by_run_id,
        id(LATER_RUN)
    );

    let run = |run: &str, at: i64| ActionExecutionRecord {
        id: Some(id(run)),
        action_id: parent.id.unwrap(),
        resource_id: None,
        start_time: at_time(at),
        end_time: at_time(at),
        is_success: true,
        result: serde_json::Value::Null,
        created_at: at_time(at),
    };
    *repo.records.lock().unwrap() = vec![run(PARENT_RUN, 1), run(LATER_RUN, 2)];
    let created: Vec<(Uuid, Vec<Uuid>)> = service
        .get_execution_records(view_receipt(parent.id.unwrap()))
        .await
        .unwrap()
        .into_iter()
        .map(|run| {
            let created = run.created.into_iter().map(|routine| routine.id).collect();
            (run.record.id.unwrap(), created)
        })
        .collect();
    assert_eq!(
        created,
        [
            (id(PARENT_RUN), vec![]),
            (id(LATER_RUN), vec![child.id.unwrap()]),
        ]
    );
}

#[tokio::test]
async fn a_respawn_answers_with_the_child_as_another_request_left_it() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let mut daily = check_replies();
    daily["trigger"] = json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" });
    let parent = service
        .create_action(&user_principal(), defining(json!([daily])))
        .await
        .unwrap();
    let spawn = || {
        spawn_request(
            json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1" }),
        )
    };
    start_run_in(&repo, &parent, PARENT_RUN);
    let SavedAction::Created(child) = service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("the first spawn creates");
    };
    let child_id = child.id.unwrap();
    let later_run = |run: &str| {
        repo.running.lock().unwrap().clear();
        start_run_in(&repo, &parent, run);
    };

    // Detached after the replace: the answer has no parent, as stored.
    later_run(LATER_RUN);
    *repo.before_spawning_run.lock().unwrap() = Some(Box::new(move |actions| {
        let child = actions.iter_mut().find(|a| a.id == Some(child_id)).unwrap();
        child.sub_routine = None;
    }));
    let SavedAction::Updated(answer) = service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("a repeated key updates");
    };
    assert_eq!(answer.id, Some(child_id));
    assert_eq!(answer.sub_routine, None);
    assert_eq!(stored_in(&repo, child_id).sub_routine, None);

    // A fresh child, deleted after the replace: not found.
    later_run(PARENT_RUN);
    let SavedAction::Created(fresh) = service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("the detached child no longer holds the key");
    };
    let fresh_id = fresh.id.unwrap();
    later_run(LATER_RUN);
    *repo.before_spawning_run.lock().unwrap() = Some(Box::new(move |actions| {
        actions.retain(|a| a.id != Some(fresh_id));
    }));
    let error = service
        .spawn_sub_routine(&user_principal(), spawn(), from_code(&parent))
        .await
        .unwrap_err();
    assert!(
        matches!(
            error.downcast_ref::<ActionPolicyError>(),
            Some(ActionPolicyError::NotFound)
        ),
        "{error:?}"
    );
}

/// A respawn that changes its child records its run in the same write, so
/// a retry of that run never reads the new firing under the old run.
#[tokio::test]
async fn a_respawn_records_its_run_in_the_write_that_changes_the_child() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let parent = service
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();
    let spawn = |at: &str| {
        spawn_request(
            json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t1" }, "key": "t1", "at": at }),
        )
    };
    start_run_in(&repo, &parent, PARENT_RUN);
    let SavedAction::Created(child) = service
        .spawn_sub_routine(
            &user_principal(),
            spawn("2026-12-03T09:00:00Z"),
            from_code(&parent),
        )
        .await
        .unwrap()
    else {
        panic!("the first spawn creates");
    };
    repo.running.lock().unwrap().clear();
    start_run_in(&repo, &parent, LATER_RUN);
    *repo.before_spawning_run.lock().unwrap() = Some(Box::new(|_| {
        panic!("a respawn that changes its child records its run with the change")
    }));
    let SavedAction::Updated(answer) = service
        .spawn_sub_routine(
            &user_principal(),
            spawn("2026-12-04T09:00:00Z"),
            from_code(&parent),
        )
        .await
        .unwrap()
    else {
        panic!("a repeated key updates");
    };
    assert_eq!(
        answer.configuration_revision,
        child.configuration_revision.next().unwrap()
    );
    let spawned_by =
        |action: &ScheduledAction| action.sub_routine.as_ref().unwrap().created_by_run_id;
    assert_eq!(spawned_by(&answer), id(LATER_RUN));
    assert_eq!(
        spawned_by(&stored_in(&repo, child.id.unwrap())),
        id(LATER_RUN)
    );
    assert!(repo.before_spawning_run.lock().unwrap().is_some());
}

/// A run that spawns its child again with a change writes itself as the
/// spawner with that change, even when another run recorded itself on the
/// child since this one read it: the firing written is this run's.
#[tokio::test]
async fn a_respawn_owns_the_firing_it_writes_after_another_runs_record() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let parent = service
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();
    let spawn = |thread: &str| {
        spawn_request(
            json!({ "subRoutine": "check_replies", "inputs": { "threadId": thread }, "key": "t1" }),
        )
    };
    start_run_in(&repo, &parent, PARENT_RUN);
    let SavedAction::Created(child) = service
        .spawn_sub_routine(&user_principal(), spawn("t1"), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("the first spawn creates");
    };
    let child_id = child.id;
    *repo.before_update.lock().unwrap() = Some(Box::new(move |actions| {
        let stored = actions.iter_mut().find(|a| a.id == child_id).unwrap();
        stored.sub_routine.as_mut().unwrap().created_by_run_id = id(LATER_RUN);
    }));
    let SavedAction::Updated(answer) = service
        .spawn_sub_routine(&user_principal(), spawn("t2"), from_code(&parent))
        .await
        .unwrap()
    else {
        panic!("a repeated key updates");
    };

    let spawned_by =
        |action: &ScheduledAction| action.sub_routine.as_ref().unwrap().created_by_run_id;
    assert_eq!(
        answer.configuration_revision,
        child.configuration_revision.next().unwrap()
    );
    assert_eq!(spawned_by(&answer), id(PARENT_RUN));
    assert_eq!(
        spawned_by(&stored_in(&repo, child.id.unwrap())),
        id(PARENT_RUN)
    );
}

/// Until the owner has the sub-routines rollout, nothing writes a task
/// that replicas older than sub-routines would refuse; a routine that
/// already holds them is still edited, and one without them saves as before.
#[tokio::test]
async fn sub_routines_are_written_only_once_their_rollout_reaches_the_owner() {
    let repo = Arc::new(FakeRepo::default());
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let off = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx.clone(),
        grants(&repo),
    )
    .with_event_routines(crate::event_runs::test_support::SubRoutinesOff)
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    );
    let on = ScheduledActionServiceImpl::new(
        Arc::clone(&repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(&repo),
    )
    .with_event_routines(Rollout(Some(false)))
    .with_code(
        Arc::new(crate::code_check::test::Checker::default()),
        Arc::new(crate::code_upgrade::NoCodeUpgrades),
    );
    let refused = |result: Result<ScheduledAction>| {
        let error = result.unwrap_err();
        assert!(
            matches!(
                error.downcast_ref::<ActionPolicyError>(),
                Some(ActionPolicyError::SubRoutinesDisabled)
            ),
            "{error:?}"
        );
    };

    refused(
        off.create_action(&user_principal(), defining(json!([check_replies()])))
            .await,
    );
    let check = off
        .check_action(
            &user_principal(),
            defining(json!([check_replies()])),
            vec![],
            vec![],
            None,
        )
        .await
        .unwrap();
    assert!(!check.ok);
    assert!(
        check
            .problems
            .iter()
            .any(|problem| problem.contains("macro.routines.create")),
        "{:?}",
        check.problems
    );

    // Without definitions it saves, and an empty list isn't stored at all.
    let plain = off
        .create_action(&user_principal(), defining(json!([])))
        .await
        .unwrap();
    assert_eq!(
        stored_in(&repo, plain.id.unwrap()).task.get("sub_routines"),
        None
    );
    let mut adding = update(defining(json!([check_replies()])));
    adding.enabled = None;
    refused(
        off.update_action(edit_receipt(plain.id.unwrap()), adding, Requester::Person)
            .await,
    );

    // Saved while the rollout reached its owner, it stays editable.
    let parent = on
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();
    let mut renamed = update(ActionConfiguration {
        automated_runs: None,
        armed_by: None,
        name: "Watch threads daily".into(),
        ..defining(json!([check_replies()]))
    });
    renamed.enabled = None;
    off.update_action(edit_receipt(parent.id.unwrap()), renamed, Requester::Person)
        .await
        .unwrap();

    // A single agent task an older replica stored with an `inputs` field it
    // didn't read holds no sub-routines, so it doesn't open the gate.
    let legacy = off
        .create_action(&user_principal(), defining(json!([])))
        .await
        .unwrap();
    for action in repo.actions.lock().unwrap().iter_mut() {
        if action.id == legacy.id {
            action.task = json!({
                "model": "model",
                "prompt": "",
                "user_prompt": "check the threads",
                "inputs": [{ "name": "threadId", "value": "t" }],
            });
        }
    }
    let mut converting = update(defining(json!([check_replies()])));
    converting.enabled = None;
    refused(
        off.update_action(
            edit_receipt(legacy.id.unwrap()),
            converting,
            Requester::Person,
        )
        .await,
    );
}

#[tokio::test]
async fn a_spawn_names_what_it_got_wrong_and_only_a_run_may_spawn() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let parent = service
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();

    assert_policy(
        service
            .spawn_sub_routine(
                &user_principal(),
                spawn_request(
                    json!({ "subRoutine": "check_replies", "inputs": { "threadId": "t" } }),
                ),
                from_code(&parent),
            )
            .await,
        ActionPolicyError::SpawnOutsideRun,
    );

    start_run_in(&repo, &parent, PARENT_RUN);
    // Both are the caller's mistakes, which the API answers 400 with.
    for (request, message) in [
        (
            json!({ "subRoutine": "check_replies" }),
            "sub-routine `check_replies` needs input `threadId`",
        ),
        (
            json!({ "subRoutine": "nope" }),
            "this routine defines no sub-routine `nope`; it defines: `check_replies`",
        ),
    ] {
        let error = service
            .spawn_sub_routine(
                &user_principal(),
                spawn_request(request),
                from_code(&parent),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(
                error.downcast_ref::<ActionPolicyError>(),
                Some(ActionPolicyError::Spawn(_))
            ),
            "{error:?}"
        );
        assert_eq!(error.to_string(), message);
    }
    let children = service
        .get_actions(user(), true, ListScope::ChildrenOf(parent.id.unwrap()))
        .await
        .unwrap();
    assert!(children.is_empty());
}

#[tokio::test]
async fn a_nul_in_a_definition_or_a_spawns_inputs_is_refused_and_saves_nothing() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, repo) = checking_service(checker);
    let mut nul = check_replies();
    nul["steps"][0]["source"] = json!("const clean = (s: string) => s.replace(/[\u{0}]/g, '');");
    assert_policy(
        service
            .create_action(&user_principal(), defining(json!([nul.clone()])))
            .await,
        ActionPolicyError::NulCharacter("the code of step 1 of sub-routine `check_replies`".into()),
    );
    assert!(repo.actions.lock().unwrap().is_empty());

    let parent = service
        .create_action(&user_principal(), defining(json!([check_replies()])))
        .await
        .unwrap();
    assert_policy(
        service
            .update_action(
                edit_receipt(parent.id.unwrap()),
                update(defining(json!([nul]))),
                Requester::Person,
            )
            .await,
        ActionPolicyError::NulCharacter("the code of step 1 of sub-routine `check_replies`".into()),
    );
    assert_eq!(stored_in(&repo, parent.id.unwrap()).task, parent.task);

    start_run_in(&repo, &parent, PARENT_RUN);
    for key in [None, Some("t1")] {
        assert_policy(
            service
                .spawn_sub_routine(
                    &user_principal(),
                    spawn_request(json!({
                        "subRoutine": "check_replies",
                        "inputs": { "threadId": "t\u{0}1" },
                        "key": key,
                    })),
                    from_code(&parent),
                )
                .await,
            ActionPolicyError::NulCharacter("input `threadId`".into()),
        );
    }
    let children = service
        .get_actions(user(), true, ListScope::ChildrenOf(parent.id.unwrap()))
        .await
        .unwrap();
    assert!(children.is_empty());
}

#[tokio::test]
async fn saving_refuses_a_sub_routine_whose_schedule_or_look_a_routine_cant_have() {
    let checker = Arc::new(crate::code_check::test::Checker::default());
    let (service, _) = checking_service(checker);
    let mut nowhere = check_replies();
    nowhere["trigger"] =
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "Mars/Base" });
    assert_policy(
        service
            .create_action(&user_principal(), defining(json!([nowhere])))
            .await,
        ActionPolicyError::InvalidSubRoutine {
            id: "check_replies".into(),
            reason: "unknown time zone `Mars/Base`".into(),
        },
    );

    let mut past = check_replies();
    past["trigger"] = json!({ "type": "cron", "schedule": "0 0 9 1 1 * 2020", "timezone": "UTC" });
    assert_policy(
        service
            .create_action(&user_principal(), defining(json!([past])))
            .await,
        ActionPolicyError::InvalidSubRoutine {
            id: "check_replies".into(),
            reason: "its schedule never runs again".into(),
        },
    );

    let mut unknown_icon = check_replies();
    unknown_icon["appearance"]["icon"]["name"] = json!("no-such-icon");
    assert_policy(
        service
            .create_action(&user_principal(), defining(json!([unknown_icon])))
            .await,
        ActionPolicyError::InvalidSubRoutine {
            id: "check_replies".into(),
            reason: "Unknown Macro icon".into(),
        },
    );

    let mut broken = check_replies();
    broken["steps"][0]["source"] = json!(
        "export async function main({ inputs, knobs }: StepContext) { bad(inputs.threadId, knobs.label); }"
    );
    let error = service
        .create_action(&user_principal(), defining(json!([broken])))
        .await
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("of sub-routine `check_replies` doesn't type-check"),
        "{error}"
    );
}
