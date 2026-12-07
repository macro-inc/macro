use super::*;
use macro_event_broker_core::Event;
use macro_event_broker_core::access::{Access, Audience, EntityRef, PublicEntityType, Stage};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

const AGENT: &str = "macro|agent@example.com";
const TRACEPARENT: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

fn received(traceparent: Option<&str>, expected_from_domain: Option<&str>) -> AgentMailTopicEvent {
    AgentMailTopicEvent::Received(MailReceivedMetadata {
        recipient_user_id: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
        message_id: "msg-1".to_owned(),
        received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
        injection_risk: InjectionRisk::Medium,
        expected_from_domain: expected_from_domain.map(str::to_owned),
        traceparent: traceparent.map(str::to_owned),
    })
}

/// Received mail reaches only the agent whose mailbox it is, as a stable
/// event about the mailbox message.
#[test]
fn received_mail_is_for_its_agent_alone() {
    let event = received(None, None);
    let Access::Public(public) = event.access().unwrap() else {
        panic!("received mail is public");
    };

    assert_eq!(public.name, "mail.received");
    assert_eq!(public.stage, Stage::Stable);
    assert_eq!(
        public.entity,
        EntityRef::new(PublicEntityType::AgentMailMessage, "msg-1")
    );
    assert_eq!(
        public.audience,
        Audience::Recipient {
            user_id: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
        }
    );
}

/// The delivered body is the published event without its routing recipient,
/// byte for byte what webhooks and streams delivered before declared access:
/// the `traceparent` and `expectedFromDomain` stay, absent when the producer
/// sent none.
#[test]
fn the_public_body_drops_only_the_recipient() {
    for (traceparent, expected_from_domain, expected) in [
        (
            Some(TRACEPARENT),
            Some("example.com"),
            serde_json::json!({
                "messageId": "msg-1",
                "receivedAt": "2026-12-01T10:00:00Z",
                "injectionRisk": "medium",
                "expectedFromDomain": "example.com",
                "traceparent": TRACEPARENT,
            }),
        ),
        (
            None,
            None,
            serde_json::json!({
                "messageId": "msg-1",
                "receivedAt": "2026-12-01T10:00:00Z",
                "injectionRisk": "medium",
            }),
        ),
    ] {
        let event = Event::with_event_id(Uuid::nil(), received(traceparent, expected_from_domain));
        let Access::Public(public) = event.event.access().unwrap() else {
            panic!("received mail is public");
        };
        let mut broker = serde_json::to_value(&event).unwrap();
        broker["metadata"]
            .as_object_mut()
            .unwrap()
            .remove("recipientUserId");
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            serde_json::json!({ "event_type": "mail.received", "metadata": expected })
        );
        assert_eq!(broker["metadata"], expected);
    }
}

/// A `mail.changed` hint is for the web app's live mailbox view: it never
/// reaches a webhook or stream.
#[test]
fn a_mailbox_change_hint_stays_internal() {
    let event = AgentMailTopicEvent::Changed(crate::MailChangedMetadata {
        recipient_user_id: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
        message_ids: vec!["msg-1".to_owned()],
    });

    assert!(matches!(event.access().unwrap(), Access::Internal { .. }));
}
