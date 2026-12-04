use super::*;
use crate::domain::agent_session_settings::AgentSessionNotificationKind;
use crate::domain::models::request::SendNotificationRequest;
use std::collections::BTreeSet;

const WORKER: Uuid = Uuid::from_u128(0x0194f1a2_0000_7000_8000_000000000011);
const MANAGER: Uuid = Uuid::from_u128(0x0194f1a2_0000_7000_8000_000000000012);

/// A notification of the given event type, standing in for each kind's real metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Settled;

impl Notification for Settled {
    const TYPE_NAME: &'static str = "agent_session_settled";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct WaitingForInput;

impl Notification for WaitingForInput {
    const TYPE_NAME: &'static str = "agent_session_waiting_for_input";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Ping;

impl Notification for Ping {
    const TYPE_NAME: &'static str = "ping";
}

fn turn_ends_off() -> AgentSessionNotificationSettings {
    AgentSessionNotificationSettings::with_disabled(&BTreeSet::from([
        AgentSessionNotificationKind::TurnEnded,
    ]))
}

fn about<T: Notification + Clone>(
    entity: Entity<'static>,
    notification: T,
    recipients: &[&MacroUserIdStr<'static>],
) -> SendNotificationRequest<'static, T, ()> {
    SendNotificationRequestBuilder {
        notification_entity: entity,
        secondary_notification_entity: None,
        notification,
        sender_id: None,
        recipient_ids: recipients.iter().map(|user| (*user).clone()).collect(),
    }
    .into_request()
}

fn session(id: Uuid) -> Entity<'static> {
    EntityType::AgentSession.with_entity_string(id.to_string())
}

fn service(repository: MockRepository) -> impl NotificationIngress {
    NotificationIngressService::new(repository, MockQueue::new(), MockStateMachine)
}

#[tokio::test]
async fn turning_off_turn_ends_skips_only_that_sessions_turn_ends() {
    let quiet = test_user_id("quiet@example.com");
    let other = test_user_id("other@example.com");
    let service = service(MockRepository::new().with_agent_session_settings(
        WORKER,
        quiet.clone(),
        turn_ends_off(),
    ));

    let settled = service
        .send_notification(about(session(WORKER), Settled, &[&quiet, &other]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(settled.notified_recipients, HashSet::from([other.clone()]));

    let waiting = service
        .send_notification(about(session(WORKER), WaitingForInput, &[&quiet]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(waiting.notified_recipients, HashSet::from([quiet.clone()]));

    let ping = service
        .send_notification(about(session(WORKER), Ping, &[&quiet]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(ping.notified_recipients, HashSet::from([quiet.clone()]));

    let other_session = service
        .send_notification(about(session(MANAGER), Settled, &[&quiet]))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(other_session.notified_recipients, HashSet::from([quiet]));
}

#[tokio::test]
async fn nothing_silences_every_kind() {
    let quiet = test_user_id("quiet@example.com");
    let service = service(MockRepository::new().with_agent_session_settings(
        WORKER,
        quiet.clone(),
        AgentSessionNotificationSettings {
            enabled: BTreeSet::new(),
        },
    ));

    for result in [
        service
            .send_notification(about(session(WORKER), Settled, &[&quiet]))
            .await,
        service
            .send_notification(about(session(WORKER), WaitingForInput, &[&quiet]))
            .await,
        service
            .send_notification(about(session(WORKER), Ping, &[&quiet]))
            .await,
    ] {
        assert!(
            result
                .unwrap()
                .is_none_or(|r| r.notified_recipients.is_empty())
        );
    }
}

#[tokio::test]
async fn a_kind_off_for_the_account_stays_off_with_the_session_allowing_it() {
    let user = test_user_id("user@example.com");
    let service = service(
        MockRepository::new()
            .with_type_disabled_user(user.clone())
            .with_agent_session_settings(
                WORKER,
                user.clone(),
                AgentSessionNotificationSettings::default(),
            ),
    );

    let result = service
        .send_notification(about(session(WORKER), Settled, &[&user]))
        .await
        .unwrap();

    assert!(result.is_none_or(|r| r.notified_recipients.is_empty()));
}

#[tokio::test]
async fn session_settings_apply_only_to_notifications_about_the_session() {
    let quiet = test_user_id("quiet@example.com");
    let service = service(MockRepository::new().with_agent_session_settings(
        WORKER,
        quiet.clone(),
        AgentSessionNotificationSettings {
            enabled: BTreeSet::new(),
        },
    ));

    // A ping about a document that happens to share the session's id.
    let result = service
        .send_notification(about(
            EntityType::Document.with_entity_string(WORKER.to_string()),
            Ping,
            &[&quiet],
        ))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(result.notified_recipients, HashSet::from([quiet]));
}
