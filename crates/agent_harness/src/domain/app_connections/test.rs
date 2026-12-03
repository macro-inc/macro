use std::sync::{Arc, Mutex};

use agent_runtime_protocol::domain::action::AgentActionId;
use agent_runtime_protocol::domain::notification::NotificationEvent;
use agent_session::domain::error::AgentSessionError;
use agent_session::domain::model::AgentSessionId;
use agent_session::domain::notifications::ProduceNotification;
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

struct FixedStanding(SessionStanding);

impl SessionStandings for FixedStanding {
    async fn standing(
        &self,
        _session_id: AgentSessionId,
    ) -> Result<SessionStanding, AgentSessionError> {
        Ok(self.0.clone())
    }
}

/// Connections as `(user, slug, display name)`.
struct Connections(Vec<(&'static str, &'static str, &'static str)>);

#[derive(Debug, thiserror::Error)]
#[error("unreachable")]
struct NeverFails;

impl ConnectedApps for Connections {
    type Err = NeverFails;

    async fn connected_app_name(
        &self,
        user: &MacroUserIdStr<'static>,
        app_slug: &str,
    ) -> Result<Option<String>, NeverFails> {
        Ok(self
            .0
            .iter()
            .find(|(owner, slug, _)| *owner == user.as_ref() && *slug == app_slug)
            .map(|(_, _, name)| (*name).to_owned()))
    }
}

#[derive(Default)]
struct RecordedNotifications(Mutex<Vec<ProduceNotification>>);

impl SessionNotifications for RecordedNotifications {
    async fn produce(&self, notification: ProduceNotification) -> Result<(), AgentSessionError> {
        self.0.lock().unwrap().push(notification);
        Ok(())
    }
}

fn user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).expect("a valid user id")
}

#[tokio::test]
async fn the_owner_connecting_notion_wakes_the_session_with_an_app_connected_event() {
    let session_id = AgentSessionId::new();
    let report_id = AgentActionId::mint();
    let notifications = Arc::new(RecordedNotifications::default());
    let service = AppConnectedContinuation::new(
        Arc::new(FixedStanding(SessionStanding {
            owner: Some(user("owner@example.com")),
            archived: false,
        })),
        Arc::new(Connections(vec![(
            "macro|owner@example.com",
            "notion",
            "Notion",
        )])),
        Arc::clone(&notifications),
    );

    for _ in 0..2 {
        service
            .continue_session(
                session_id,
                &user("owner@example.com"),
                "notion",
                Some(report_id),
            )
            .await
            .unwrap();
    }

    let produced = notifications.0.lock().unwrap();
    assert_eq!(produced.len(), 2);
    let event = &produced[0];
    assert_eq!(event.session_id, session_id);
    assert_eq!(event.subject_id, "notion");
    assert!(event.wake);
    assert_eq!(
        event.event,
        NotificationEvent::AppConnected {
            app: "Notion".into()
        }
    );
    assert_eq!(
        event.dedupe_key, produced[1].dedupe_key,
        "a retried report produces the event once"
    );
}

#[tokio::test]
async fn someone_other_than_the_owner_cannot_continue_the_session() {
    let notifications = Arc::new(RecordedNotifications::default());
    let service = AppConnectedContinuation::new(
        Arc::new(FixedStanding(SessionStanding {
            owner: Some(user("owner@example.com")),
            archived: false,
        })),
        Arc::new(Connections(vec![(
            "macro|editor@example.com",
            "notion",
            "Notion",
        )])),
        Arc::clone(&notifications),
    );

    let result = service
        .continue_session(
            AgentSessionId::new(),
            &user("editor@example.com"),
            "notion",
            None,
        )
        .await;

    assert!(matches!(result, Err(AppConnectedError::NotOwner)));
    assert!(notifications.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_app_the_owner_has_not_connected_sends_nothing() {
    let notifications = Arc::new(RecordedNotifications::default());
    let service = AppConnectedContinuation::new(
        Arc::new(FixedStanding(SessionStanding {
            owner: Some(user("owner@example.com")),
            archived: false,
        })),
        Arc::new(Connections(vec![])),
        Arc::clone(&notifications),
    );

    let result = service
        .continue_session(
            AgentSessionId::new(),
            &user("owner@example.com"),
            "notion",
            None,
        )
        .await;

    assert!(matches!(result, Err(AppConnectedError::NotConnected(slug)) if slug == "notion"));
    assert!(notifications.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_archived_session_is_not_continued() {
    let notifications = Arc::new(RecordedNotifications::default());
    let service = AppConnectedContinuation::new(
        Arc::new(FixedStanding(SessionStanding {
            owner: Some(user("owner@example.com")),
            archived: true,
        })),
        Arc::new(Connections(vec![(
            "macro|owner@example.com",
            "notion",
            "Notion",
        )])),
        Arc::clone(&notifications),
    );

    let result = service
        .continue_session(
            AgentSessionId::new(),
            &user("owner@example.com"),
            "notion",
            None,
        )
        .await;

    assert!(matches!(result, Err(AppConnectedError::Archived)));
    assert!(notifications.0.lock().unwrap().is_empty());
}

fn review_event(
    event: NotificationEvent,
) -> agent_runtime_protocol::domain::notification::Notification {
    agent_runtime_protocol::domain::notification::Notification {
        id: macro_uuid::generate_uuid_v7(),
        subject_id: "review".into(),
        created_at: "2026-12-03T00:00:00Z".into(),
        event,
    }
}

fn decided_by(
    by: &MacroUserIdStr<'static>,
) -> agent_runtime_protocol::domain::notification::ReviewOutcome {
    use agent_runtime_protocol::domain::notification::{
        DecisionOutcome, DecisionVia, ReviewOutcome,
    };
    ReviewOutcome {
        outcome: DecisionOutcome::Approved,
        by: by.to_string(),
        via: DecisionVia::Card,
        items: Vec::new(),
    }
}

/// Only reviews the owner decided, and the settled actions of those, are the
/// owner's own review events; anything else, or nothing, is not.
#[test]
fn owners_own_review_events_are_only_the_owners_decisions() {
    use agent_runtime_protocol::domain::notification::{ImportPlan, ReviewSettlement};
    let owner = user("owner@example.com");
    let other = user("other@example.com");
    let decided = review_event(NotificationEvent::ReviewDecided(decided_by(&owner)));
    let settled = review_event(NotificationEvent::ReviewSettled(ReviewSettlement::Actions(
        decided_by(&owner),
    )));
    assert!(owners_own_review_events(
        &[decided.clone(), settled.clone()],
        &owner
    ));
    assert!(!owners_own_review_events(&[], &owner));
    assert!(!owners_own_review_events(
        std::slice::from_ref(&decided),
        &other
    ));
    let planned = review_event(NotificationEvent::ImportPlanned(ImportPlan {
        source: Default::default(),
        copy: 1,
        task_lists: 0,
        skipped: 0,
        by_hand: 0,
    }));
    assert!(!owners_own_review_events(&[decided, planned], &owner));
    let connected = review_event(NotificationEvent::AppConnected {
        app: "Notion".into(),
    });
    assert!(!owners_own_review_events(&[settled, connected], &owner));
    // A settled import names nobody, so it is never the owner's own.
    let imported = review_event(NotificationEvent::ReviewSettled(ReviewSettlement::Import {
        import: serde_json::from_value(serde_json::json!({
            "outcome": "completed",
            "imported": 0, "planned": 0, "documents": 0, "databases": 0,
            "databaseRows": 0, "taskLists": 0, "taskRows": 0, "skipped": 0,
            "notWritten": 0, "sharedWithTeam": 0, "alreadyInMacro": 0,
            "waitingOnTeammates": 0, "failures": [], "handItems": []
        }))
        .unwrap(),
    }));
    assert!(!owners_own_review_events(&[imported], &owner));
}
