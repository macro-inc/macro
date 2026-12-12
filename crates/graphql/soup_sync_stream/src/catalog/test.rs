use crate::calendar::MaterializedRange;
use crate::catalog::{LANE_QUERIES, LaneQuery};
use crate::lane::{LaneKind, LanePaging, LanePlan, soup_continuation};
use crate::request::SyncPlan;
use apollo_compiler::{
    ExecutableDocument, Schema, request::coerce_variable_values, response::JsonMap,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

/// What each lane runs at [`now`]: its first input, and its input once it
/// completed with the watermark 2026-10-01 (`updatedSince`, which starts
/// `CATCH_UP_OVERLAP` earlier). Update it with the lane.
const EXPECTED_LANES: &str = include_str!("test/expected_lanes.json");
const WATERMARK: &str = "2026-10-01T00:00:00.000Z";
const SCHEMA: &str = include_str!("../../../../../static_assets/schema.graphql");

fn now() -> DateTime<Utc> {
    "2026-11-02T12:00:00Z".parse().unwrap()
}

fn plan(body: Value) -> SyncPlan {
    SyncPlan::from_json(
        crate::test_support::with_client_queries(body)
            .to_string()
            .as_bytes(),
        now(),
        None,
        MaterializedRange::around(now()),
    )
    .unwrap()
}

fn initial(lane: &LanePlan) -> &Value {
    &lane.draft.variables["input"]["initial"]
}

fn expected(pass: &str) -> Vec<Value> {
    let lanes: Value = serde_json::from_str(EXPECTED_LANES).unwrap();
    lanes[pass]
        .as_array()
        .unwrap()
        .iter()
        .filter(|lane| lane.get("id").is_some())
        .cloned()
        .collect()
}

#[test]
fn every_lane_runs_its_expected_query_and_first_input() {
    for pass in ["first", "second"] {
        let plan = plan(json!({ "protocol": 1, "pass": pass }));
        let expected = expected(pass);
        let ids = plan
            .lanes
            .iter()
            .map(|lane| lane.draft.id.as_str())
            .collect::<Vec<_>>();
        let expected_ids = expected
            .iter()
            .map(|lane| lane["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(ids, expected_ids, "{pass} pass order");
        for (lane, expected) in plan.lanes.iter().zip(&expected) {
            let id = lane.draft.id.as_str();
            assert_eq!(lane.draft.operation_name, expected["operationName"], "{id}");
            assert_eq!(initial(lane), &expected["input"], "{id}");
            assert_eq!(
                serde_json::to_value(&lane.draft.kind).unwrap(),
                expected["kind"],
                "{id}"
            );
            assert_eq!(
                lane.draft.max_items.map(u64::from),
                expected["maxItems"].as_u64(),
                "{id}"
            );
            let restart = expected["restartOnRun"].as_bool().unwrap();
            assert_eq!(
                lane.draft.resumable,
                !restart && matches!(lane.draft.kind, LaneKind::Hydrate { .. }),
                "{id}"
            );
            assert_eq!(
                lane.draft.pass_started_at, "2026-11-02T12:00:00.000Z",
                "{id}"
            );
        }
    }
}

#[test]
fn a_completed_lane_catches_up_from_its_watermark() {
    for pass in ["first", "second"] {
        let expected = expected(pass);
        let saved = expected
            .iter()
            .map(|lane| json!({ "id": lane["id"], "completedAt": "2026-11-01T00:00:00.000Z", "watermark": WATERMARK }))
            .collect::<Vec<_>>();
        let plan = plan(json!({ "protocol": 1, "pass": pass, "lanes": saved }));
        for (lane, expected) in plan.lanes.iter().zip(&expected) {
            let caught_up = lane.draft.resumable;
            let want = if caught_up {
                &expected["updatedSince"]
            } else {
                &expected["input"]
            };
            assert_eq!(initial(lane), want, "{}", lane.draft.id);
        }
    }
}

#[test]
fn minimal_lanes_select_the_fields_local_filtering_needs() {
    let plan = plan(json!({ "protocol": 1, "pass": "first" }));
    for id in ["tasks", "documents-recent"] {
        let lane = plan
            .lanes
            .iter()
            .find(|lane| lane.draft.id.as_str() == id)
            .unwrap();
        // The client sends its documents without whitespace; compare without.
        let unspaced = |text: &str| text.split_whitespace().collect::<String>();
        let query = unspaced(&lane.draft.query);
        for field in [
            "cacheProjection",
            "name",
            "ownerId",
            "fileType",
            "projectId",
            "createdAt",
            "updatedAt",
            "viewedAt",
            "deletedAt",
            "isFavorited",
            "subType { __typename ... on GraphqlTaskSubType { isCompleted } }",
            "properties { id propertyDefinitionId value { ...SoupPropertyValueFields } }",
            "notifications { __typename id entityId entityType state }",
            "fragment SoupPropertyValueFields on GraphqlPropertyValue",
        ] {
            assert!(query.contains(&unspaced(field)), "{id} selects {field}");
        }
        // The cache refuses this lane's pages when their rows are incomplete.
        assert!(lane_query(lane).complete_projections, "{id}");
    }
}

/// Fresh, resumed and caught-up lanes of both passes, calendar windows
/// included.
fn every_planned_lane() -> Vec<LanePlan> {
    let mut lanes = Vec::new();
    for pass in ["first", "second"] {
        let calendar = json!({ "timeZone": "America/New_York", "coverage": [] });
        lanes.extend(plan(json!({ "protocol": 1, "pass": pass, "calendar": calendar })).lanes);
        let saved = expected(pass)
            .iter()
            .map(|lane| {
                json!({
                    "id": lane["id"],
                    "resume": { "cursor": "c1", "items": 10, "passStartedAt": "2026-11-01T00:00:00.000Z" },
                })
            })
            .collect::<Vec<_>>();
        lanes.extend(plan(json!({ "protocol": 1, "pass": pass, "lanes": saved })).lanes);
        let saved = expected(pass)
            .iter()
            .map(|lane| json!({ "id": lane["id"], "completedAt": WATERMARK, "watermark": WATERMARK }))
            .collect::<Vec<_>>();
        lanes.extend(plan(json!({ "protocol": 1, "pass": pass, "lanes": saved })).lanes);
    }
    lanes
}

#[test]
fn queries_and_variables_are_valid_against_the_server_schema() {
    let schema = Schema::parse_and_validate(SCHEMA, "schema.graphql").unwrap();
    let lanes = every_planned_lane();
    assert!(
        lanes
            .iter()
            .any(|lane| lane.draft.id.as_str().starts_with("calendar-far-"))
    );
    for lane in &lanes {
        let id = lane.draft.id.as_str();
        let document =
            ExecutableDocument::parse_and_validate(&schema, &*lane.draft.query, "lane.graphql")
                .unwrap_or_else(|errors| panic!("{id}: {errors}"));
        let operation = document
            .operations
            .get(Some(lane.draft.operation_name))
            .unwrap_or_else(|_| panic!("{id} has its operation"));
        let mut pages = vec![lane.draft.variables.clone()];
        // The page after the first, as the lane loop continues it.
        let mut next = lane.draft.variables.clone();
        match &lane.draft.paging {
            LanePaging::Calendar { .. } => {
                next["input"]["after"] = json!("cursor");
            }
            LanePaging::Soup { carried } => {
                next.insert(
                    "input".to_owned(),
                    soup_continuation(carried, "cursor".to_owned()),
                );
            }
        }
        pages.push(next);
        for variables in pages {
            let values: JsonMap = serde_json::from_value(Value::Object(variables)).unwrap();
            coerce_variable_values(&schema, operation, &values)
                .unwrap_or_else(|error| panic!("{id} variables: {error:?}"));
        }
    }
}

#[test]
fn queries_carry_no_client_only_directives() {
    for lane in every_planned_lane() {
        assert!(!lane.draft.query.contains('@'), "{}", lane.draft.id);
    }
}

fn lane_query(lane: &LanePlan) -> &'static LaneQuery {
    LANE_QUERIES
        .iter()
        .find(|query| query.operation == lane.draft.operation_name)
        .unwrap_or_else(|| panic!("{} runs a query missing from LANE_QUERIES", lane.draft.id))
}

#[test]
fn every_lane_runs_a_listed_query() {
    for lane in every_planned_lane() {
        lane_query(&lane);
    }
}

#[test]
fn the_web_app_sends_every_lane_query() {
    let queries = crate::test_support::client_queries();
    for query in LANE_QUERIES {
        assert!(
            queries.get(query.operation).is_some(),
            "the web app sends no {} document",
            query.operation
        );
    }
}

/// A listing that sends its scope lanes back for a record they lack must
/// list what they hydrate, no more and no less: a record only one side has is
/// either fetched again every run or deleted after every fetch.
#[test]
fn a_refetching_listing_names_exactly_what_its_scope_lanes_hydrate() {
    let lanes = ["first", "second"]
        .into_iter()
        .flat_map(|pass| plan(json!({ "protocol": 1, "pass": pass })).lanes)
        .collect::<Vec<_>>();
    let selection = |lane: &LanePlan| {
        let input = initial(lane);
        (
            input["filters"].clone(),
            input["expand"].clone(),
            input["emailView"].clone(),
        )
    };
    let mut checked = Vec::new();
    for listing in &lanes {
        let LaneKind::Membership {
            scopes,
            refetch: true,
        } = &listing.draft.kind
        else {
            continue;
        };
        assert_eq!(
            initial(listing)["sortMethod"],
            "CREATED_AT",
            "{}",
            listing.draft.id
        );
        for scope in scopes {
            let hydrated = lanes
                .iter()
                .find(|lane| lane.draft.id == *scope)
                .unwrap_or_else(|| panic!("{} scopes a lane no pass runs", listing.draft.id));
            assert_eq!(
                selection(listing),
                selection(hydrated),
                "{} lists other records than {} hydrates",
                listing.draft.id,
                hydrated.draft.id,
            );
        }
        checked.push(listing.draft.id.as_str());
    }
    for id in ["crm-companies-ids", "crm-contacts-ids", "documents-ids"] {
        assert!(checked.contains(&id), "{id} is not a refetching listing");
    }
}
