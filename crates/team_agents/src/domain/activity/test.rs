use macro_user_id::cowlike::CowLike as _;
use std::collections::HashMap;
use std::sync::Mutex;

use chrono::DateTime;

use super::*;

const TEAM: Uuid = Uuid::from_u128(7);
const WITH_ADA: Uuid = Uuid::from_u128(1);
const WITH_GRACE: Uuid = Uuid::from_u128(2);

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// Keeps one line per agent and answers a write only when it changed, as
/// the Postgres store does.
#[derive(Default)]
struct FakeStore {
    rows: Mutex<HashMap<String, Activity>>,
}

impl ActivityStore for FakeStore {
    type Err = FakeError;

    async fn write(
        &self,
        agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: ActivityKind,
        listening_until: Option<DateTime<chrono::Utc>>,
    ) -> Result<Option<Activity>, FakeError> {
        let mut rows = self.rows.lock().unwrap();
        if rows.get(agent.as_ref()).is_some_and(|stored| {
            stored.line == *line && stored.kind == kind && stored.listening_until == listening_until
        }) {
            return Ok(None);
        }
        let activity = Activity {
            line: line.clone(),
            kind,
            at: DateTime::UNIX_EPOCH,
            listening_until,
        };
        rows.insert(agent.as_ref().to_owned(), activity.clone());
        Ok(Some(activity))
    }

    async fn read(&self, agent: &MacroUserIdStr<'_>) -> Result<Option<Activity>, FakeError> {
        Ok(self.rows.lock().unwrap().get(agent.as_ref()).cloned())
    }
}

/// A screen that is or isn't watched, the agent's direct messages and who
/// views each (`None`: the lookup fails), and what was pushed.
#[derive(Default)]
struct FakeAudience {
    screen: bool,
    viewers: Vec<(Uuid, Option<Vec<&'static str>>)>,
    /// Each push call's batch.
    pushed: Mutex<Vec<Vec<DmPush>>>,
    /// How many times anything was looked up.
    lookups: Mutex<Vec<&'static str>>,
}

impl DirectMessageViewers for FakeAudience {
    type Err = FakeError;

    async fn direct_messages(&self, _agent: &MacroUserIdStr<'_>) -> Result<Vec<Uuid>, FakeError> {
        self.lookups.lock().unwrap().push("direct_messages");
        Ok(self.viewers.iter().map(|(channel, _)| *channel).collect())
    }

    async fn viewers(&self, channel: Uuid) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        let (_, viewers) = self
            .viewers
            .iter()
            .find(|(known, _)| *known == channel)
            .unwrap();
        viewers
            .as_ref()
            .map(|viewers| {
                viewers
                    .iter()
                    .map(|viewer| MacroUserIdStr::parse_from_str(viewer).unwrap().into_owned())
                    .collect()
            })
            .ok_or(FakeError)
    }
}

impl ActivityAudience for FakeAudience {
    async fn screen_watched(
        &self,
        team_id: Uuid,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeError> {
        assert_eq!(team_id, TEAM);
        self.lookups.lock().unwrap().push("screen");
        Ok(self.screen)
    }

    async fn push(&self, pushes: Vec<DmPush>) -> Result<(), FakeError> {
        self.pushed.lock().unwrap().push(pushes);
        Ok(())
    }
}

#[test]
fn a_line_is_trimmed_and_holds_at_most_eighty_characters_without_control_characters() {
    assert_eq!(
        ActivityLine::try_new("  Solving the CAPTCHA…  ")
            .unwrap()
            .as_str(),
        "Solving the CAPTCHA…"
    );
    assert_eq!(
        ActivityLine::try_new(" \t "),
        Err(InvalidActivityLine::Empty)
    );
    assert_eq!(
        ActivityLine::try_new(&"é".repeat(80)).unwrap().as_str(),
        "é".repeat(80)
    );
    assert_eq!(
        ActivityLine::try_new(&"a".repeat(81)),
        Err(InvalidActivityLine::TooLong)
    );
    assert_eq!(
        ActivityLine::try_new("Reading\nthe inbox"),
        Err(InvalidActivityLine::ControlCharacter)
    );
}

#[test]
fn a_stored_line_round_trips_through_its_notification() {
    let agent = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let change: ActivityChange = serde_json::from_str(
        r#"{"user_id":"macro|bot@agents.macro.invalid","activity":{"line":"Reading the inbox","kind":"working","at":"2026-12-01T18:04:18.123456+00:00"}}"#,
    )
    .unwrap();
    assert_eq!(change.user_id, agent);
    assert_eq!(change.activity.line.as_str(), "Reading the inbox");
    assert_eq!(change.activity.kind, ActivityKind::Working);
    assert_eq!(
        serde_json::to_value(&change.activity).unwrap(),
        serde_json::json!({
            "line": "Reading the inbox",
            "kind": "working",
            "at": "2026-12-01T18:04:18.123456Z",
        })
    );
}

#[tokio::test]
async fn asking_who_watches_writes_nothing() {
    let agent = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let reports = ActivityReports::new(
        FakeStore::default(),
        FakeAudience {
            screen: true,
            ..FakeAudience::default()
        },
    );

    let reported = reports
        .report(
            &agent,
            TEAM,
            ActivityReport {
                line: None,
                kind: ActivityKind::Working,
                listening_until: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        reported.watching,
        Watching {
            screen: true,
            dm: false
        }
    );
    assert!(reported.watching.watched());
    assert!(!reported.changed);
    assert_eq!(reports.store.read(&agent).await.unwrap(), None);
}

#[tokio::test]
async fn a_changed_line_is_pushed_to_the_people_viewing_a_direct_message_and_the_same_line_is_not()
{
    let agent = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let reports = ActivityReports::new(
        FakeStore::default(),
        FakeAudience {
            screen: false,
            viewers: vec![
                (
                    WITH_ADA,
                    Some(vec![
                        "macro|ada@example.com",
                        "macro|bot@agents.macro.invalid",
                    ]),
                ),
                (WITH_GRACE, Some(vec![])),
            ],
            ..FakeAudience::default()
        },
    );
    let report = ActivityReport {
        line: Some(ActivityLine::try_new("Reading the inbox").unwrap()),
        kind: ActivityKind::Working,
        listening_until: None,
    };

    let first = reports.report(&agent, TEAM, report.clone()).await.unwrap();
    let again = reports.report(&agent, TEAM, report).await.unwrap();

    assert_eq!(
        first,
        Reported {
            watching: Watching {
                screen: false,
                dm: true
            },
            changed: true,
            dm_channels: 2,
            failed_lookups: 0,
            pushed: 1,
            push_failed: false,
            reused: false,
        }
    );
    assert_eq!(
        again,
        Reported {
            watching: Watching {
                screen: false,
                dm: true
            },
            changed: false,
            dm_channels: 0,
            failed_lookups: 0,
            pushed: 0,
            push_failed: false,
            reused: true,
        }
    );
    let pushed = reports.audience.pushed.lock().unwrap().clone();
    assert_eq!(
        pushed,
        vec![vec![DmPush {
            users: vec![
                MacroUserIdStr::parse_from_str("macro|ada@example.com")
                    .unwrap()
                    .into_owned(),
            ],
            activity: DmActivity {
                team_agent_id: agent.clone(),
                channel_id: WITH_ADA,
                activity: Activity {
                    line: ActivityLine::try_new("Reading the inbox").unwrap(),
                    kind: ActivityKind::Working,
                    at: DateTime::UNIX_EPOCH,
                    listening_until: None,
                },
            },
        }]]
    );
    assert_eq!(
        serde_json::to_value(&pushed[0][0].activity).unwrap(),
        serde_json::json!({
            "team_agent_id": "macro|bot@agents.macro.invalid",
            "channel_id": WITH_ADA,
            "activity": {
                "line": "Reading the inbox",
                "kind": "working",
                "at": "1970-01-01T00:00:00Z",
            },
        })
    );
}

#[tokio::test]
async fn a_direct_message_only_the_agent_views_or_whose_viewers_cannot_be_read_is_unwatched() {
    let agent = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let reports = ActivityReports::new(
        FakeStore::default(),
        FakeAudience {
            screen: false,
            viewers: vec![
                (WITH_ADA, Some(vec!["macro|bot@agents.macro.invalid"])),
                (WITH_GRACE, None),
            ],
            ..FakeAudience::default()
        },
    );

    let reported = reports
        .report(
            &agent,
            TEAM,
            ActivityReport {
                line: Some(ActivityLine::try_new("Idle").unwrap()),
                kind: ActivityKind::Idle,
                listening_until: None,
            },
        )
        .await
        .unwrap();

    assert_eq!(
        reported,
        Reported {
            watching: Watching {
                screen: false,
                dm: false
            },
            changed: true,
            dm_channels: 2,
            failed_lookups: 1,
            pushed: 0,
            push_failed: false,
            reused: false,
        }
    );
    assert!(!reported.watching.watched());
    assert!(reports.audience.pushed.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn unchanged_reports_reuse_who_watched_for_a_moment_and_direct_messages_for_a_minute() {
    let agent = MacroUserIdStr::parse_from_str("macro|bot@agents.macro.invalid")
        .unwrap()
        .into_owned();
    let reports = ActivityReports::new(
        FakeStore::default(),
        FakeAudience {
            screen: true,
            viewers: vec![(WITH_ADA, Some(vec![]))],
            ..FakeAudience::default()
        },
    );
    let ask = ActivityReport {
        line: None,
        kind: ActivityKind::Working,
        listening_until: None,
    };

    let first = reports.report(&agent, TEAM, ask.clone()).await.unwrap();
    let soon = reports.report(&agent, TEAM, ask.clone()).await.unwrap();
    tokio::time::advance(WATCHING_REUSED_FOR).await;
    let later = reports.report(&agent, TEAM, ask.clone()).await.unwrap();
    tokio::time::advance(DIRECT_MESSAGES_KEPT_FOR).await;
    let much_later = reports.report(&agent, TEAM, ask).await.unwrap();
    let changed = reports
        .report(
            &agent,
            TEAM,
            ActivityReport {
                line: Some(ActivityLine::try_new("Reading the inbox").unwrap()),
                kind: ActivityKind::Working,
                listening_until: None,
            },
        )
        .await
        .unwrap();

    assert!(!first.reused);
    assert!(soon.reused);
    assert_eq!(soon.watching, first.watching);
    assert!(!later.reused);
    assert!(!much_later.reused);
    // A changed line always looks, however recent the last report.
    assert!(!changed.reused);
    assert_eq!(
        *reports.audience.lookups.lock().unwrap(),
        vec![
            "screen",
            "direct_messages",
            "screen",
            "screen",
            "direct_messages",
            "screen",
        ]
    );
}
