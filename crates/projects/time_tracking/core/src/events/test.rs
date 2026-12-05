use super::*;
use macro_event_broker_core::access::{Access, Audience, EntityRef, EntityType, Stage};

fn change() -> TimeEntryChange {
    TimeEntryChange {
        entry_id: Uuid::from_u128(1),
        task_id: "00000000-0000-0000-0000-000000000002".to_owned(),
        user_id: MacroUserIdStr::try_from("macro|logger@example.com".to_owned()).unwrap(),
        minutes: 45,
        entry_date: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
        source: TimeEntrySource::Timer,
        total_minutes: 90,
    }
}

/// Time on a task reaches whoever can see the task, as a preview event
/// about the task's document.
#[test]
fn time_entries_reach_the_tasks_accessors() {
    for (event, name) in [
        (TimeEntryTopicEvent::Logged(change()), "time_entry.logged"),
        (TimeEntryTopicEvent::Updated(change()), "time_entry.updated"),
        (TimeEntryTopicEvent::Deleted(change()), "time_entry.deleted"),
    ] {
        let Access::Public(public) = event.access().unwrap() else {
            panic!("{name} is public");
        };
        assert_eq!(public.name, name);
        assert_eq!(public.stage, Stage::Preview);
        assert_eq!(
            public.entity,
            EntityRef::new(EntityType::Document, change().task_id)
        );
        assert_eq!(
            public.audience,
            Audience::Entity {
                entity_type: EntityType::Document,
                entity_id: change().task_id,
            }
        );
        let payload = serde_json::to_value(public.payload.as_ref()).unwrap();
        assert_eq!(payload["event_type"], name);
    }
}

#[test]
fn the_public_body_is_the_change() {
    let event = TimeEntryTopicEvent::Logged(change());
    let Access::Public(public) = event.access().unwrap() else {
        panic!("public");
    };
    assert_eq!(
        serde_json::to_value(public.payload.as_ref()).unwrap(),
        serde_json::json!({
            "event_type": "time_entry.logged",
            "metadata": {
                "entry_id": "00000000-0000-0000-0000-000000000001",
                "task_id": "00000000-0000-0000-0000-000000000002",
                "user_id": "macro|logger@example.com",
                "minutes": 45,
                "entry_date": "2026-12-01",
                "source": "timer",
                "total_minutes": 90
            }
        })
    );
}
