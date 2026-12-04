use super::*;
use activity_core::models::NameChange;
use activity_core::{Action, Activity, Actor, CommonAction, DomainActivity, EntityType};

const CHANNEL: Uuid = Uuid::from_u128(10);

/// A channel fact as the channels domain would record it.
struct ChannelFact(String, Action);

impl DomainActivity for ChannelFact {
    const ENTITY_TYPE: EntityType = EntityType::Channel;

    fn entity_id(&self) -> &str {
        &self.0
    }

    fn into_action(self) -> Action {
        self.1
    }
}

fn actor() -> Actor<'static> {
    Actor::new_from_user("macro|test@example.com".to_owned().try_into().unwrap())
}

fn channel_fact(channel: &str, action: Action) -> Activity {
    Activity::from_domain(
        Uuid::from_u128(1),
        0,
        actor(),
        None,
        ChannelFact(channel.to_owned(), action),
        chrono::Utc::now(),
    )
}

#[test]
fn live_activity_finds_the_timeline_its_reads_would_show() {
    let renamed = || {
        Action::Renamed(NameChange {
            from: None,
            to: Some("New".into()),
        })
    };
    assert_eq!(
        timeline_parent(&channel_fact(&CHANNEL.to_string(), renamed())),
        Some(MessageParent::Channel(CHANNEL))
    );
    assert_eq!(
        timeline_parent(&channel_fact(&CHANNEL.to_string(), Action::Edited)),
        None,
        "edits are not timeline facts"
    );
    assert_eq!(
        timeline_parent(&channel_fact("not-a-channel", renamed())),
        None
    );

    // Parents without a timeline source never receive live activity.
    let task = Activity::common(
        Uuid::from_u128(2),
        0,
        actor(),
        None,
        EntityType::Document,
        "task-1",
        CommonAction::Created,
        chrono::Utc::now(),
    );
    assert_eq!(timeline_parent(&task), None);
}

#[test]
fn a_channel_timeline_shows_an_agents_request_inline() {
    let request = activity_core::Action::AgentRequested(activity_core::AgentRequest {
        request_id: uuid::Uuid::from_u128(1),
        agent_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
            "macro|agent@example.com".to_string(),
        )
        .expect("valid user id"),
        kind: activity_core::AgentRequestKind::Credential {
            need: activity_core::AgentCredentialNeed::Login,
            host: None,
        },
        purpose: "Sign in to the billing site".into(),
        expires_at: "2026-12-04T12:00:00Z".parse().expect("valid time"),
        addressed_to: vec![],
    });
    assert!(CHANNEL_TIMELINE.includes(&request));
    assert!(!CHANNEL_TIMELINE.includes(&activity_core::Action::Messaged));
}
