//! The first complete CRM listing on a cache judges the cached records no
//! scope lane recorded: those cached before the listing existed, which the
//! server never names again once the viewer lost them.

use super::*;
use crate::crm::{COMPANY, CONTACT};
use crate::host_projections::{SoupSyncHooks, SyncClock};
use cache_core::engine::BeginOptimisticWrite;
use cache_core::store::Storage;
use cache_core::sync::{SyncJudgment, SyncRunResult, SyncStartArgs};
use cache_core::value::EntityKey;

struct Clock;

impl SyncClock for Clock {
    fn monotonic_ms(&self) -> f64 {
        0.0
    }

    fn wall_clock_ms(&self) -> i64 {
        0
    }
}

const IDS: &str = "query SoupSyncIds($input: SoupInput!) { user { id soup(input: $input) { items { __typename id } nextCursor } } }";
const PASS: &str = "2026-11-01T00:00:00.000Z";

/// The server catalog's first inputs, as `soup_sync_stream` plans them.
const CATALOG: &str =
    include_str!("../../../../../graphql/soup_sync_stream/src/catalog/test/expected_lanes.json");

/// The first input the server plans for the listing `lane`.
fn catalog_listing(lane: &str) -> Value {
    let catalog: Value = serde_json::from_str(CATALOG).unwrap();
    catalog["first"]
        .as_array()
        .unwrap()
        .iter()
        .find(|planned| planned["id"] == lane)
        .unwrap_or_else(|| panic!("{lane} is not in the catalog"))["input"]
        .clone()
}

fn companies_listing() -> Value {
    catalog_listing("crm-companies-ids")
}

fn contacts_listing() -> Value {
    catalog_listing("crm-contacts-ids")
}

/// Runs a stream of one listing, `lane` over `scope`, that names `listed`
/// (typename and number) and ends with `reason`.
async fn list(
    engine: &mut Engine<cache_turso::TursoStorage>,
    lane: &str,
    scope: &str,
    listing: Value,
    listed: &[(&str, u128)],
    reason: &str,
) -> SyncRunResult {
    let args: SyncStartArgs = serde_json::from_value(json!({
        "url": "https://api.example.test/items/soup/graphql/stream",
        "headers": {},
        "pass": "first",
        "queries": { "SoupSyncIds": IDS },
    }))
    .unwrap();
    let items = listed
        .iter()
        .map(|(typename, n)| json!({ "__typename": typename, "id": id(*n) }))
        .collect::<Vec<_>>();
    let frames = [
        json!({
            "type": "lane", "lane": lane, "operationName": "SoupSyncIds", "paging": "soup",
            "kind": { "kind": "membership", "scopes": [scope], "refetch": true },
            "passStartedAt": PASS,
        }),
        json!({
            "type": "page", "lane": lane, "page": 0,
            "variables": { "input": { "initial": listing } },
            "response": { "data": { "user": { "id": VIEWER, "soup": {
                "items": items, "nextCursor": null,
            } } } },
            "items": items.len(),
        }),
        json!({
            "type": "laneDone", "lane": lane, "pages": 1, "items": items.len(),
            "reason": reason,
        }),
        json!({ "type": "end", "reason": "complete" }),
    ];
    let stream = frames
        .iter()
        .flat_map(|frame| {
            let mut line = serde_json::to_vec(frame).unwrap();
            line.push(b'\n');
            line
        })
        .collect::<Vec<_>>();
    let mut run = engine.sync_begin(&args, 0.0).await.unwrap();
    run.push_bytes(&stream).unwrap();
    while engine
        .sync_apply_next(&mut run, &SoupSyncHooks(Clock))
        .await
        .unwrap()
        .is_some()
    {}
    run.finish(0.0).unwrap()
}

fn judgment(result: &SyncRunResult) -> Option<SyncJudgment> {
    result.lanes.iter().find_map(|lane| lane.judgment)
}

async fn cached(
    engine: &Engine<cache_turso::TursoStorage>,
    typename: &str,
    ids: &[u128],
) -> Vec<bool> {
    let keys = ids
        .iter()
        .map(|n| EntityKey::entity(typename, &[&id(*n)]))
        .collect::<Vec<_>>();
    engine
        .storage()
        .get_batch(&keys)
        .await
        .unwrap()
        .iter()
        .map(Option::is_some)
        .collect()
}

/// A queued create that names `item`, as the web writes it optimistically.
async fn queue_write(engine: &mut Engine<cache_turso::TursoStorage>, item: Value) {
    let data = created(vec![item]);
    let mutations = crate::optimistic_projection_mutations(&data, 1);
    engine
        .begin_optimistic_write_with_projections(
            None,
            BeginOptimisticWrite {
                client_metadata: None,
                task_dependency_recipe: None,
                uuid: "00000000-0000-0000-0000-000000003000",
                query: CREATE,
                operation_name: Some("CreateCrmContact"),
                variables: &Map::new(),
                data: &data,
                link_patches: &[],
                revalidations: &[],
                created_at_ms: 1,
                identity_bindings: &[],
            },
            mutations,
        )
        .await
        .unwrap();
}

#[test]
fn a_company_cached_before_the_listing_and_made_private_leaves_on_its_first_complete_run() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-02-01T00:00:00Z";
        // Cached before the update, by reads that record no members: 1 stays
        // visible, 2 is made private, 3 is archived (an admin still sees it),
        // and 4 has a write still queued.
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, at, None),
                company(2, false, at, None),
                company(3, true, at, None),
                company(4, false, at, None),
            ]),
        )
        .await;
        queue_write(&mut engine, company(4, false, "2026-02-02T00:00:00Z", None)).await;
        // A Companies list omitted 2 since, which marked its cached copy stale.
        write_first_page(
            &mut engine,
            "SoupPreviewPage",
            quick_access(),
            "VIEWED_UPDATED",
            vec![company(1, false, at, None), company(4, false, at, None)],
            Value::Null,
        )
        .await;

        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[(COMPANY, 1), (COMPANY, 4)],
            "complete",
        )
        .await;
        assert_eq!(
            judgment(&result),
            Some(SyncJudgment {
                judged: 4,
                kept_listed: 2,
                kept_outside_filter: 1,
                deleted: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(
            cached(&engine, COMPANY, &[1, 2, 3, 4]).await,
            [true, false, true, true]
        );
    });
}

#[test]
fn a_queued_write_keeps_a_company_the_listing_leaves_out() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-02-01T00:00:00Z";
        write(&mut engine, PAGE, &page(vec![company(4, false, at, None)])).await;
        queue_write(&mut engine, company(4, false, "2026-02-02T00:00:00Z", None)).await;
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "complete",
        )
        .await;
        assert_eq!(
            judgment(&result),
            Some(SyncJudgment {
                judged: 1,
                kept_queued_write: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(cached(&engine, COMPANY, &[4]).await, [true]);
    });
}

#[test]
fn a_company_deleted_by_the_judgment_comes_back_on_its_next_read() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-02-01T00:00:00Z";
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(1, false, at, None),
                company(2, false, at, None),
            ]),
        )
        .await;
        list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[(COMPANY, 1)],
            "complete",
        )
        .await;
        assert_eq!(cached(&engine, COMPANY, &[2]).await, [false]);

        // Wrongly judged (shared back meanwhile, say): the next list that
        // shows it writes it again, and local lists hold it.
        write(&mut engine, PAGE, &page(vec![company(2, false, at, None)])).await;
        assert_eq!(cached(&engine, COMPANY, &[2]).await, [true]);
        assert_eq!(
            local(&mut engine, quick_access(), "VIEWED_UPDATED", "DESC").await,
            companies(&[2, 1])
        );
    });
}

#[test]
fn a_listing_judges_unrecorded_records_once_and_only_once_complete() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-02-01T00:00:00Z";
        write(&mut engine, PAGE, &page(vec![company(2, false, at, None)])).await;

        // A listing cut short by its item cap is no evidence.
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "maxItems",
        )
        .await;
        assert_eq!(judgment(&result), None);
        assert_eq!(cached(&engine, COMPANY, &[2]).await, [true]);

        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "complete",
        )
        .await;
        assert_eq!(judgment(&result).map(|judged| judged.deleted), Some(1));

        // Records cached after that are left to their own removals.
        write(&mut engine, PAGE, &page(vec![company(5, false, at, None)])).await;
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "complete",
        )
        .await;
        assert_eq!(judgment(&result), None);
        assert_eq!(cached(&engine, COMPANY, &[5]).await, [true]);
    });
}

#[test]
fn a_contact_listing_keeps_the_contacts_the_server_lists_another_in_place_of() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-03-01T00:00:00Z";
        let mut twin = contact(11, None, at, at);
        twin["contactEmail"] = json!(" C10@Example.com");
        write(
            &mut engine,
            PAGE,
            &page(vec![
                contact(10, None, at, at),
                twin,
                contact(12, None, at, at),
            ]),
        )
        .await;
        // Cached by a read that selects no email: whether the server lists
        // a twin in its place can't be told.
        let mut unknown = contact(13, None, at, at);
        unknown.as_object_mut().unwrap().remove("contactEmail");
        write(
            &mut engine,
            &PAGE.replace("contactEmail: emailAddress", ""),
            &page(vec![unknown]),
        )
        .await;
        // The companies listing judges companies only.
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "complete",
        )
        .await;
        assert_eq!(judgment(&result).map(|judged| judged.judged), Some(0));

        let result = list(
            &mut engine,
            "crm-contacts-ids",
            "crm-contacts",
            contacts_listing(),
            &[(CONTACT, 10)],
            "complete",
        )
        .await;
        assert_eq!(
            judgment(&result),
            Some(SyncJudgment {
                judged: 4,
                kept_listed: 1,
                kept_shared_email: 2,
                deleted: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(
            cached(&engine, CONTACT, &[10, 11, 12, 13]).await,
            [true, true, false, true]
        );
    });
}

#[test]
fn the_catalogs_crm_listings_compile_to_local_queries() {
    for listing in [companies_listing(), contacts_listing()] {
        let variables = json!({ "input": { "initial": listing } });
        assert!(
            crate::crm::filter_query(variables.as_object().unwrap()).is_some(),
            "{listing}"
        );
    }
}

#[test]
fn a_company_changed_near_the_pass_is_kept_as_the_listing_may_have_missed_it() {
    pollster::block_on(async {
        let mut engine = engine();
        // Updated five minutes before the pass started: made visible after
        // the scan passed it, or read from a lagging replica.
        write(
            &mut engine,
            PAGE,
            &page(vec![
                company(6, false, "2026-10-31T23:55:00Z", None),
                company(7, false, "2026-10-31T23:40:00Z", None),
            ]),
        )
        .await;
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &[],
            "complete",
        )
        .await;
        assert_eq!(
            judgment(&result),
            Some(SyncJudgment {
                judged: 2,
                kept_recent: 1,
                deleted: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(cached(&engine, COMPANY, &[6, 7]).await, [true, false]);
    });
}

#[test]
fn a_listing_judges_every_page_of_cached_records() {
    pollster::block_on(async {
        let mut engine = engine();
        let at = "2026-02-01T00:00:00Z";
        let ids = (1..=1_100).collect::<Vec<u128>>();
        write(
            &mut engine,
            PAGE,
            &page(ids.iter().map(|n| company(*n, false, at, None)).collect()),
        )
        .await;
        let listed = ids
            .iter()
            .filter(|n| *n % 2 == 0)
            .map(|n| (COMPANY, *n))
            .collect::<Vec<_>>();
        let result = list(
            &mut engine,
            "crm-companies-ids",
            "crm-companies",
            companies_listing(),
            &listed,
            "complete",
        )
        .await;
        assert_eq!(
            judgment(&result),
            Some(SyncJudgment {
                judged: 1_100,
                kept_listed: 550,
                deleted: 550,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(
            cached(&engine, COMPANY, &[1, 2, 1_099, 1_100]).await,
            [false, true, false, true]
        );
    });
}
