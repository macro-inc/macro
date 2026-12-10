use macro_event_broker_core::access::EventAccess;
use macro_event_broker_core::access::{
    Access, AccessError, Audience, EntityRef, EntityType, Stage,
};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;
use uuid::Uuid;

use super::{
    CalendarEventMetadata, CalendarLinkDisconnectedMetadata, CalendarMacroEvent, CalendarTopicEvent,
};
use macro_event_broker_core::MacroEvent as _;

const OWNER: &str = "macro|owner@example.com";

fn metadata(owner_id: &str) -> CalendarEventMetadata {
    CalendarEventMetadata {
        event_id: Uuid::nil(),
        owner_id: owner_id.to_owned(),
    }
}

#[test]
fn calendar_events_reach_only_the_owner() {
    for (event, name) in [
        (
            CalendarTopicEvent::Created(metadata(OWNER)),
            "calendar_event.created",
        ),
        (
            CalendarTopicEvent::Updated(metadata(OWNER)),
            "calendar_event.updated",
        ),
        (
            CalendarTopicEvent::Deleted(metadata(OWNER)),
            "calendar_event.deleted",
        ),
    ] {
        let Access::Public(public) = event.access().expect("valid access") else {
            panic!("{name} must be public");
        };
        assert_eq!(public.name, name);
        assert_eq!(public.stage, Stage::Preview);
        assert_eq!(
            public.entity,
            EntityRef::new(EntityType::CalendarEvent, Uuid::nil().to_string())
        );
        assert_eq!(
            public.audience,
            Audience::Recipient {
                user_id: MacroUserIdStr::try_from(OWNER.to_owned()).unwrap(),
            }
        );
        assert_eq!(
            serde_json::to_value(public.payload.as_ref()).unwrap(),
            json!({
                "event_type": name,
                "metadata": { "event_id": "00000000-0000-0000-0000-000000000000" }
            })
        );
    }
}

#[test]
fn a_malformed_owner_is_rejected() {
    assert_eq!(
        CalendarTopicEvent::Created(metadata("not-a-user")).access(),
        Err(AccessError::InvalidEntityId {
            entity_type: "user",
            entity_id: "not-a-user".to_owned(),
        })
    );
}

#[test]
fn link_disconnected_is_internal_and_keyed_by_link_id() {
    let link_id = Uuid::now_v7();
    let topic_event = CalendarTopicEvent::LinkDisconnected(CalendarLinkDisconnectedMetadata {
        email_link_id: link_id,
    });
    assert!(matches!(topic_event.access(), Ok(Access::Internal { .. })));

    let macro_event = CalendarMacroEvent::for_change(topic_event);
    assert_eq!(macro_event.key(), link_id.to_string());
    assert_eq!(
        serde_json::to_value(&macro_event.event().event).unwrap(),
        json!({
            "calendar.link_disconnected": {
                "email_link_id": link_id.to_string(),
            }
        })
    );
}
