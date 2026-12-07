use std::sync::Mutex;

use macro_user_id::cowlike::CowLike as _;

use super::*;

const TEAM: Uuid = Uuid::from_u128(7);
const WITH_ADA: Uuid = Uuid::from_u128(1);
const AGENT: &str = "macro|bot@agents.macro.invalid";

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// Knows one agent teammate, [`AGENT`], and the task `task-1`, which it
/// is assigned to; every other task has only people assigned.
struct OneTeammate;

impl TaskTeammates for OneTeammate {
    type Err = FakeError;

    async fn teammates(&self, change: &TaskChange) -> Result<Vec<TaskTeammate>, FakeError> {
        let assigned = change.task_id == "task-1";
        let named = change.named_users.iter().any(|user| user == AGENT);
        if !assigned && !named {
            return Ok(Vec::new());
        }
        Ok(vec![TaskTeammate {
            agent: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
            team_id: TEAM,
        }])
    }
}

/// Ada views her direct message with the agent, and so does the agent's
/// own process; records each push batch.
#[derive(Default)]
struct AdaViewsTheDm {
    pushed: Mutex<Vec<Vec<DmTasksPush>>>,
}

impl DirectMessageViewers for AdaViewsTheDm {
    type Err = FakeError;

    async fn direct_messages(&self, _agent: &MacroUserIdStr<'_>) -> Result<Vec<Uuid>, FakeError> {
        Ok(vec![WITH_ADA])
    }

    async fn viewers(&self, _channel: Uuid) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        Ok(vec![
            MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
            MacroUserIdStr::parse_from_str("macro|ada@example.com")
                .unwrap()
                .into_owned(),
        ])
    }
}

impl TasksAudience for AdaViewsTheDm {
    async fn push_tasks_changed(&self, pushes: Vec<DmTasksPush>) -> Result<(), FakeError> {
        self.pushed.lock().unwrap().push(pushes);
        Ok(())
    }
}

#[tokio::test]
async fn a_task_assigned_to_an_agent_tells_its_dm_viewers_but_never_the_agent() {
    let pushes = TasksChangedPushes::new(OneTeammate, AdaViewsTheDm::default());

    let changed = pushes
        .changed(&TaskChange {
            task_id: "task-1".to_owned(),
            named_users: Vec::new(),
        })
        .await
        .unwrap();

    assert_eq!(
        changed,
        TasksChanged {
            teammates: 1,
            pushed_now: 1,
            delayed: 0,
            coalesced: 0,
        }
    );
    assert_eq!(
        *pushes.audience.pushed.lock().unwrap(),
        vec![vec![DmTasksPush {
            users: vec![
                MacroUserIdStr::parse_from_str("macro|ada@example.com")
                    .unwrap()
                    .into_owned()
            ],
            message: DmTasksChanged {
                team_agent_id: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
                channel_id: WITH_ADA,
            },
        }]]
    );
}

#[tokio::test]
async fn a_task_only_people_are_assigned_to_pushes_nothing() {
    let pushes = TasksChangedPushes::new(OneTeammate, AdaViewsTheDm::default());

    let changed = pushes
        .changed(&TaskChange {
            task_id: "task-2".to_owned(),
            named_users: vec!["macro|ada@example.com".to_owned()],
        })
        .await
        .unwrap();

    assert_eq!(changed, TasksChanged::default());
    assert!(pushes.audience.pushed.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_agent_taken_off_a_task_is_told_too() {
    let pushes = TasksChangedPushes::new(OneTeammate, AdaViewsTheDm::default());

    let changed = pushes
        .changed(&TaskChange {
            task_id: "task-2".to_owned(),
            named_users: vec![AGENT.to_owned()],
        })
        .await
        .unwrap();

    assert_eq!(changed.pushed_now, 1);
    assert_eq!(pushes.audience.pushed.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_second_change_within_the_interval_waits_instead_of_pushing_again() {
    let pushes = TasksChangedPushes::new(OneTeammate, AdaViewsTheDm::default());
    let change = TaskChange {
        task_id: "task-1".to_owned(),
        named_users: Vec::new(),
    };

    pushes.changed(&change).await.unwrap();
    let second = pushes.changed(&change).await.unwrap();
    let third = pushes.changed(&change).await.unwrap();

    assert_eq!(second.delayed, 1);
    assert_eq!(third.coalesced, 1);
    assert_eq!(pushes.audience.pushed.lock().unwrap().len(), 1);
}

#[test]
fn an_agent_is_pushed_to_at_most_once_an_interval_and_a_burst_waits_for_one_push() {
    let agent = MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned();
    let other = MacroUserIdStr::parse_from_str("macro|other@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let start = Instant::now();
    let mut throttle = PushThrottle::default();

    assert_eq!(throttle.admit(&agent, start), Admission::Now);
    assert_eq!(
        throttle.admit(&agent, start + Duration::from_millis(300)),
        Admission::After(Duration::from_millis(700))
    );
    assert_eq!(
        throttle.admit(&agent, start + Duration::from_millis(600)),
        Admission::Coalesced
    );
    // Another agent has an interval of its own.
    assert_eq!(
        throttle.admit(&other, start + Duration::from_millis(600)),
        Admission::Now
    );

    // The waiting push goes when the interval ends, and starts the next.
    throttle.sent(&agent, start + PUSH_INTERVAL);
    assert_eq!(
        throttle.admit(&agent, start + Duration::from_millis(1_500)),
        Admission::After(Duration::from_millis(500))
    );
    throttle.sent(&agent, start + Duration::from_millis(2_000));

    // A change after a quiet interval goes at once.
    assert_eq!(
        throttle.admit(&agent, start + Duration::from_millis(3_000)),
        Admission::Now
    );
}
