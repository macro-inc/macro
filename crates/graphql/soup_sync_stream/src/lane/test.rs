use super::*;
use serde_json::json;

const QUERY: &str = "query Tasks($input: SoupInput!) { user { id soup(input: $input) { items { id } nextCursor } } }";

fn draft(query: &'static str, operation_name: &'static str) -> LaneDraft {
    LaneDraft {
        id: LaneId::try_from("tasks".to_owned()).unwrap(),
        query: query.into(),
        operation_name,
        variables: Map::from_iter([(INPUT_VARIABLE.to_owned(), json!({ "initial": {} }))]),
        paging: LanePaging::Soup {
            carried: Map::new(),
        },
        kind: LaneKind::Hydrate { members: true },
        max_items: None,
        items_before: 0,
        resumable: true,
        pass_started_at: "2026-11-02T12:00:00.000Z".to_owned(),
        budget: PageBudget::Operation,
    }
}

#[test]
fn lane_ids_are_lowercase_digits_and_dashes() {
    for valid in ["tasks", "calendar-near-0", &"a".repeat(64)] {
        assert!(LaneId::try_from(valid.to_owned()).is_ok(), "{valid}");
    }
    for invalid in ["", "Tasks", "tasks_ids", "tâches", &"a".repeat(65)] {
        assert!(LaneId::try_from(invalid.to_owned()).is_err(), "{invalid}");
    }
}

#[test]
fn a_lane_that_cannot_run_is_refused() {
    for (query, operation) in [
        ("query {", "Tasks"),
        (QUERY, "Other"),
        ("mutation Tasks { touch }", "Tasks"),
        ("{ user { id } }", "Tasks"),
    ] {
        assert!(
            LanePlan::new(draft(query, operation)).is_err(),
            "{query} {operation}"
        );
    }
    assert!(LanePlan::new(draft(QUERY, "Tasks")).is_ok());
}

#[test]
fn kinds_serialize_as_the_cache_reads_them() {
    let scopes = vec![LaneId::try_from("tasks".to_owned()).unwrap()];
    assert_eq!(
        serde_json::to_value(LaneKind::Hydrate { members: true }).unwrap(),
        json!({ "kind": "hydrate", "members": true })
    );
    assert_eq!(
        serde_json::to_value(LaneKind::Membership {
            scopes,
            refetch: true
        })
        .unwrap(),
        json!({ "kind": "membership", "scopes": ["tasks"], "refetch": true })
    );
    assert_eq!(
        serde_json::to_value(LaneKind::Calendar {
            coverage: vec![CalendarSpan {
                kind: crate::calendar::SpanKind::AllDay,
                start: 1,
                end: 2,
            }]
        })
        .unwrap(),
        json!({ "kind": "calendar", "coverage": [{ "kind": "allDay", "start": 1, "end": 2 }] })
    );
}
