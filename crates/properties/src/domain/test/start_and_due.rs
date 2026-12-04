//! Whatever writes them, a start date never lands after the due date.

use super::*;
use models_properties::api::requests::SetPropertyValue;
use models_properties::shared::DateValue;

type RecordedPropertyWrites = Arc<Mutex<Vec<(Uuid, Option<PropertyValue>)>>>;

fn date_definition(id: Uuid, display_name: &str) -> PropertyDefinition {
    PropertyDefinition {
        id,
        owner: PropertyOwner::System,
        display_name: display_name.into(),
        data_type: DataType::Date,
        is_multi_select: false,
        specific_entity_type: None,
        created_at: event_timestamp(),
        updated_at: event_timestamp(),
        is_system: true,
        is_metadata: false,
    }
}

fn at(value: &str) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339(value)
        .unwrap()
        .with_timezone(&chrono::Utc)
}

fn day(value: &str) -> PropertyValue {
    PropertyValue::Date(DateValue::new(at(value)))
}

fn timed(value: &str) -> PropertyValue {
    PropertyValue::Date(DateValue::with_time(at(value)))
}

/// A repo over one initiative holding `stored` for the date it is not writing,
/// which records the values written for each definition.
fn repo_with(
    written: Uuid,
    other: Uuid,
    stored: Option<PropertyValue>,
    writes: RecordedPropertyWrites,
) -> MockPropertiesRepo {
    let mut repo = MockPropertiesRepo::new();
    let name = if written == SystemPropertyKey::START_DATE_UUID {
        "Start Date"
    } else {
        "Due Date"
    };
    let definition = date_definition(written, name);
    repo.expect_get_property_definition()
        .return_once(move |_| Box::pin(async move { Ok(Some(definition)) }));
    repo.expect_get_entity_property_value()
        .withf(move |_, kind, definition| *kind == EntityType::Initiative && *definition == other)
        .return_once(move |_, _, _| Box::pin(async move { Ok(stored) }));
    repo.expect_upsert_entity_property()
        .returning(move |id, kind, definition, value| {
            writes.lock().unwrap().push((definition, value.clone()));
            let snapshot = entity_property_mutation(id, kind, definition, value);
            Box::pin(async move { Ok(snapshot) })
        });
    repo
}

async fn write(
    written: Uuid,
    other: Uuid,
    stored: Option<PropertyValue>,
    value: SetPropertyValue,
) -> (Vec<(Uuid, Option<PropertyValue>)>, usize) {
    let writes = Arc::new(Mutex::new(Vec::new()));
    let events = RecordingEventBroker::default();
    let service = service_with_event_broker(
        repo_with(written, other, stored, writes.clone()),
        events.clone(),
    );
    service
        .set_entity_property(
            &edit_receipt("project-1", EntityType::Initiative),
            written,
            Some(value),
        )
        .await
        .unwrap();
    let writes = writes.lock().unwrap().clone();
    (writes, events.events().len())
}

const START: Uuid = SystemPropertyKey::START_DATE_UUID;
const DUE: Uuid = SystemPropertyKey::DUE_DATE_UUID;

#[tokio::test]
async fn a_start_the_day_after_a_due_date_held_at_its_end_is_moved_to_it() {
    let (writes, _) = write(
        START,
        DUE,
        Some(day("2026-11-28T07:59:59.999Z")),
        SetPropertyValue::Date {
            value: at("2026-11-28T08:00:00Z"),
            has_time: false,
            time_zone: None,
        },
    )
    .await;

    assert_eq!(writes, [(START, Some(day("2026-11-28T07:59:59.999Z")))]);
}

#[tokio::test]
async fn a_start_after_the_due_date_is_stored_as_the_due_date() {
    let (writes, events) = write(
        START,
        DUE,
        Some(day("2026-11-27T08:00:00Z")),
        SetPropertyValue::Date {
            value: at("2026-11-30T08:00:00Z"),
            has_time: false,
            time_zone: None,
        },
    )
    .await;

    assert_eq!(writes, [(START, Some(day("2026-11-27T08:00:00Z")))]);
    assert_eq!(events, 1);
}

#[tokio::test]
async fn a_start_on_or_before_the_due_date_or_with_none_is_stored_as_set() {
    for (due, start) in [
        (Some(day("2026-11-27T08:00:00Z")), "2026-11-27T08:00:00Z"),
        (Some(day("2026-11-27T08:00:00Z")), "2026-11-23T08:00:00Z"),
        // A due date picked as a suggestion is held at the end of its day.
        (
            Some(day("2026-11-28T07:59:59.999Z")),
            "2026-11-27T08:00:00Z",
        ),
        (None, "2026-11-30T08:00:00Z"),
    ] {
        let (writes, _) = write(
            START,
            DUE,
            due,
            SetPropertyValue::Date {
                value: at(start),
                has_time: false,
                time_zone: None,
            },
        )
        .await;

        assert_eq!(writes, [(START, Some(day(start)))]);
    }
}

#[tokio::test]
async fn a_due_date_before_the_start_pulls_the_start_back_first() {
    let (writes, events) = write(
        DUE,
        START,
        Some(day("2026-11-23T08:00:00Z")),
        SetPropertyValue::Date {
            value: at("2026-11-20T08:00:00Z"),
            has_time: false,
            time_zone: None,
        },
    )
    .await;

    assert_eq!(
        writes,
        [
            (START, Some(day("2026-11-20T08:00:00Z"))),
            (DUE, Some(day("2026-11-20T08:00:00Z"))),
        ]
    );
    assert_eq!(events, 2);
}

#[tokio::test]
async fn a_due_date_on_or_after_the_start_leaves_the_start_alone() {
    for start in [
        Some(day("2026-11-23T08:00:00Z")),
        Some(day("2026-11-27T08:00:00Z")),
        None,
    ] {
        let (writes, events) = write(
            DUE,
            START,
            start,
            SetPropertyValue::Date {
                value: at("2026-11-27T08:00:00Z"),
                has_time: false,
                time_zone: None,
            },
        )
        .await;

        assert_eq!(writes, [(DUE, Some(day("2026-11-27T08:00:00Z")))]);
        assert_eq!(events, 1);
    }
}

#[tokio::test]
async fn a_due_time_earlier_than_the_start_time_pulls_the_start_to_it() {
    let (writes, _) = write(
        DUE,
        START,
        Some(timed("2026-11-24T22:00:00Z")),
        SetPropertyValue::Date {
            value: at("2026-11-24T19:00:00Z"),
            has_time: true,
            time_zone: None,
        },
    )
    .await;

    assert_eq!(
        writes,
        [
            (START, Some(timed("2026-11-24T19:00:00Z"))),
            (DUE, Some(timed("2026-11-24T19:00:00Z"))),
        ]
    );
}

#[tokio::test]
async fn clearing_the_due_date_keeps_the_start() {
    let writes = Arc::new(Mutex::new(Vec::new()));
    let mut repo = MockPropertiesRepo::new();
    let definition = date_definition(DUE, "Due Date");
    repo.expect_get_property_definition()
        .return_once(move |_| Box::pin(async move { Ok(Some(definition)) }));
    repo.expect_get_entity_property_value().times(0);
    let recorded = writes.clone();
    repo.expect_upsert_entity_property()
        .returning(move |id, kind, definition, value| {
            recorded.lock().unwrap().push((definition, value.clone()));
            let snapshot = entity_property_mutation(id, kind, definition, value);
            Box::pin(async move { Ok(snapshot) })
        });
    let service = service_with_event_broker(repo, RecordingEventBroker::default());

    service
        .set_entity_property(
            &edit_receipt("project-1", EntityType::Initiative),
            DUE,
            None,
        )
        .await
        .unwrap();

    assert_eq!(*writes.lock().unwrap(), [(DUE, None)]);
}

/// `time` on `date` in `zone`, as an instant.
fn local(zone: chrono_tz::Tz, date: &str, time: &str) -> chrono::DateTime<chrono::Utc> {
    use chrono::TimeZone;
    let local =
        chrono::NaiveDateTime::parse_from_str(&format!("{date} {time}"), "%Y-%m-%d %H:%M").unwrap();
    zone.from_local_datetime(&local)
        .single()
        .unwrap()
        .with_timezone(&chrono::Utc)
}

const ZONES: [chrono_tz::Tz; 4] = [
    chrono_tz::America::Los_Angeles,
    chrono_tz::Europe::Berlin,
    chrono_tz::Pacific::Auckland,
    chrono_tz::UTC,
];

#[tokio::test]
async fn a_timed_start_on_a_whole_day_due_date_is_kept_in_the_writers_zone() {
    let cases = ZONES
        .into_iter()
        .flat_map(|zone| [(zone, "2026-11-24", "15:00"), (zone, "2026-11-24", "23:59")])
        .chain([
            // Daylight saving ends or begins on these days.
            (chrono_tz::America::Los_Angeles, "2026-11-01", "23:30"),
            (chrono_tz::Europe::Berlin, "2026-10-25", "23:30"),
            (chrono_tz::Pacific::Auckland, "2026-09-27", "23:30"),
        ]);
    for (zone, date, time) in cases {
        let due = day(&format!("{date}T00:00:00Z"));
        let start = local(zone, date, time);
        let (writes, _) = write(
            START,
            DUE,
            Some(due.clone()),
            SetPropertyValue::Date {
                value: start,
                has_time: true,
                time_zone: Some(zone),
            },
        )
        .await;
        assert_eq!(
            writes,
            [(
                START,
                Some(PropertyValue::Date(DateValue::with_time(start)))
            )],
            "{zone} {date} {time}"
        );
    }
}

#[tokio::test]
async fn without_a_zone_a_start_later_that_day_is_still_moved_to_the_due_date() {
    let start = local(chrono_tz::America::Los_Angeles, "2026-11-24", "15:00");
    let (writes, _) = write(
        START,
        DUE,
        Some(day("2026-11-24T00:00:00Z")),
        SetPropertyValue::Date {
            value: start,
            has_time: true,
            time_zone: None,
        },
    )
    .await;
    assert_eq!(writes, [(START, Some(day("2026-11-24T00:00:00Z")))]);
}

#[tokio::test]
async fn a_start_on_a_later_day_is_moved_to_a_whole_day_due_date_in_every_zone() {
    for zone in ZONES {
        for start in [
            PropertyValue::Date(DateValue::with_time(local(zone, "2026-11-25", "00:00"))),
            day("2026-11-25T00:00:00Z"),
        ] {
            let PropertyValue::Date(date) = start else {
                unreachable!()
            };
            let (writes, _) = write(
                START,
                DUE,
                Some(day("2026-11-24T00:00:00Z")),
                SetPropertyValue::Date {
                    value: date.at(),
                    has_time: date.has_time(),
                    time_zone: Some(zone),
                },
            )
            .await;
            assert_eq!(
                writes,
                [(START, Some(day("2026-11-24T00:00:00Z")))],
                "{zone} {date:?}"
            );
        }
    }
}

#[tokio::test]
async fn a_whole_day_due_date_on_a_timed_starts_day_leaves_the_start_alone() {
    for zone in ZONES {
        let (writes, events) = write(
            DUE,
            START,
            Some(timed(&local(zone, "2026-11-24", "15:00").to_rfc3339())),
            SetPropertyValue::Date {
                value: at("2026-11-24T00:00:00Z"),
                has_time: false,
                time_zone: Some(zone),
            },
        )
        .await;
        assert_eq!(writes, [(DUE, Some(day("2026-11-24T00:00:00Z")))], "{zone}");
        assert_eq!(events, 1);
    }
}

#[tokio::test]
async fn two_times_compare_by_instant_even_with_a_zone() {
    let (writes, _) = write(
        DUE,
        START,
        Some(timed("2026-11-24T22:00:00Z")),
        SetPropertyValue::Date {
            value: at("2026-11-24T19:00:00Z"),
            has_time: true,
            time_zone: Some(chrono_tz::UTC),
        },
    )
    .await;
    assert_eq!(writes[0], (START, Some(timed("2026-11-24T19:00:00Z"))));
}

#[tokio::test]
async fn an_older_whole_day_names_the_day_its_instant_falls_on() {
    let los_angeles = chrono_tz::America::Los_Angeles;
    // Local midnight of Nov 24 in Los Angeles, as dates were written there
    // before, followed by a start at 15:00 that day.
    let start = local(los_angeles, "2026-11-24", "15:00");
    let (writes, _) = write(
        START,
        DUE,
        Some(day("2026-11-24T08:00:00Z")),
        SetPropertyValue::Date {
            value: start,
            has_time: true,
            time_zone: Some(los_angeles),
        },
    )
    .await;
    assert_eq!(
        writes,
        [(
            START,
            Some(PropertyValue::Date(DateValue::with_time(start)))
        )]
    );
}
