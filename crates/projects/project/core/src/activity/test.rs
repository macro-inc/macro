use super::super::{
    events::{InitiativeChange, InitiativeEventActor, InitiativeTopicEvent},
    models::InitiativeId,
};
use activity_core::{ActivitySource, Actor, Ingest};
use chrono::{TimeZone, Utc};

fn id(value: u128) -> InitiativeId {
    InitiativeId::from_uuid(uuid::Uuid::from_u128(value))
}
fn actor() -> Option<InitiativeEventActor> {
    Some(InitiativeEventActor {
        actor: Actor::try_from("macro|teo@macro.com".to_string()).unwrap(),
        on_behalf_of: None,
    })
}
fn time() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 22, 12, 0, 0).unwrap()
}

#[test]
fn unattributable_mutations_are_ignored_but_purges_are_applied() {
    let change = InitiativeChange {
        initiative_id: id(1),
        attribution: None,
        occurred_at: time(),
        lost_access: Vec::new(),
        folder_id: None,
        parent_folder_id: None,
        previous_parent_folder_id: None,
    };
    assert_eq!(
        InitiativeTopicEvent::Created(change).ingest(uuid::Uuid::from_u128(9)),
        Ingest::Ignore
    );
    assert_eq!(
        InitiativeTopicEvent::Purged {
            initiative_id: id(1),
            audience_user_ids: Vec::new(),
            folder_id: None,
            parent_folder_id: None,
        }
        .ingest(uuid::Uuid::from_u128(9)),
        Ingest::Purge(vec![(
            activity_core::EntityType::Initiative,
            id(1).to_string()
        )])
    );
}

#[test]
fn attributed_lifecycle_changes_record_one_stable_row() {
    let change = InitiativeChange {
        initiative_id: id(1),
        attribution: actor(),
        occurred_at: time(),
        lost_access: Vec::new(),
        folder_id: None,
        parent_folder_id: None,
        previous_parent_folder_id: None,
    };
    let event_id = uuid::Uuid::from_u128(9);
    for (event, action) in [
        (InitiativeTopicEvent::Created(change.clone()), "created"),
        (InitiativeTopicEvent::Updated(change), "edited"),
    ] {
        let ingest = event.ingest(event_id);
        assert_eq!(ingest, event.ingest(event_id));
        let Ingest::Insert(rows) = ingest else {
            panic!("activities");
        };
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].entity_id, id(1).to_string());
        assert_eq!(rows[0].action.to_columns().0, action);
    }
}

#[test]
fn appearance_events_do_not_ingest_history() {
    let event = InitiativeTopicEvent::AppearanceChanged {
        change: InitiativeChange {
            initiative_id: id(1),
            attribution: actor(),
            occurred_at: time(),
            lost_access: Vec::new(),
            folder_id: None,
            parent_folder_id: None,
            previous_parent_folder_id: None,
        },
        appearance: activity_core::AppearanceChange {
            from: None,
            to: None,
        },
    };
    assert_eq!(event.ingest(uuid::Uuid::now_v7()), Ingest::Ignore);
}
