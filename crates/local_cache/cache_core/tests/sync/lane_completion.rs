//! What a lane's `laneDone` commits besides its own state.

use super::*;

fn lane_done_capped(lane: &str, pages: u64, items: u64) -> Json {
    json!({"type": "laneDone", "lane": lane, "pages": pages, "items": items, "reason": "maxItems"})
}

fn ids_page(lane: &str, ids: &[u128]) -> Json {
    let mut page = soup_page(lane, 0, ids, None);
    for item in page["response"]["data"]["user"]["soup"]["items"]
        .as_array_mut()
        .unwrap()
    {
        item.as_object_mut().unwrap().remove("name");
    }
    page
}

/// A listing page naming `ids`, each with its record's creation time.
fn ids_page_created(lane: &str, ids: &[(u128, &str)]) -> Json {
    let numbers = ids.iter().map(|(n, _)| *n).collect::<Vec<_>>();
    let mut page = ids_page(lane, &numbers);
    let items = page["response"]["data"]["user"]["soup"]["items"]
        .as_array_mut()
        .unwrap();
    for (item, (_, created_at)) in items.iter_mut().zip(ids) {
        item["metadata"] = json!({"createdAt": created_at});
    }
    page
}

fn tasks_and_ids() -> Plan {
    args(vec![
        lane(
            "tasks",
            TASKS,
            "soup",
            json!({"kind": "hydrate", "members": true}),
        ),
        lane(
            "tasks-ids",
            TASK_IDS,
            "soup",
            json!({"kind": "membership", "scopes": ["tasks"], "refetch": true}),
        ),
    ])
}

async fn lane_state(engine: &Engine<InMemoryStorage>, id: &str) -> cache_core::sync::SyncLaneState {
    engine
        .sync_lane_states()
        .await
        .unwrap()
        .into_iter()
        .find(|state| state.id == id)
        .unwrap()
}

#[test]
fn a_capped_calendar_window_commits_its_watermark_but_no_coverage() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let coverage =
            json!([{"kind": "timed", "start": MONDAY_MS, "end": MONDAY_MS + 7 * DAY_MS}]);
        let plan = args(vec![lane(
            "calendar-1",
            OCCURRENCES,
            "calendar",
            json!({"kind": "calendar", "coverage": coverage}),
        )]);
        let mut run = start(&mut engine, &plan).await;
        let page = json!({
            "type": "page", "lane": "calendar-1", "page": 0,
            "variables": {"input": {}},
            "response": {"data": {"user": {"id": "viewer", "calendarOccurrences": {
                "nodes": [], "hasNextPage": true, "endCursor": "e1",
                "watermark": [{"linkId": "l1", "seq": "9"}],
            }}}},
            "items": 0,
            "resume": null,
        });
        let stream = ndjson(&[page, lane_done_capped("calendar-1", 1, 0), end("complete")]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        let range = engine
            .calendar_range(&CalendarRangeRequest {
                start_ms: MONDAY_MS,
                end_ms: MONDAY_MS + 7 * DAY_MS,
                start_day: MONDAY_DAY,
                end_day: MONDAY_DAY + 7,
                event_key: None,
            })
            .await
            .unwrap()
            .value;
        assert!(
            range
                .gaps
                .iter()
                .any(|gap| gap.kind == CalendarSpanKind::Timed)
        );
        assert_eq!(
            range.watermark,
            Some(vec![CalendarLinkWatermark {
                link_id: "l1".into(),
                seq: 9,
            }])
        );
    });
}

#[test]
fn a_listed_record_no_scope_lane_delivered_makes_the_scopes_run_whole_again() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1], None),
            lane_done("tasks", 1, 1),
            ids_page("tasks-ids", &[1]),
            lane_done("tasks-ids", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert!(!run.finish(0.0).unwrap().refetch);
        // Every listed record is a member: the next run catches up.
        assert_eq!(
            lane_state(&engine, "tasks").await.watermark.as_deref(),
            Some(PASS)
        );

        // A catch-up pass delivers nothing, but task 2 was shared meanwhile.
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[], None),
            lane_done("tasks", 1, 0),
            ids_page("tasks-ids", &[1, 2]),
            lane_done("tasks-ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        // The host runs the pass again at once, instead of on the next run.
        assert!(run.finish(0.0).unwrap().refetch);
        let tasks = lane_state(&engine, "tasks").await;
        assert_eq!((tasks.watermark, tasks.completed_at), (None, None));
        assert!(
            lane_state(&engine, "tasks-ids")
                .await
                .completed_at
                .is_some()
        );

        let run = engine.sync_begin(&tasks_and_ids().args, 0.0).await.unwrap();
        let lanes = run.request_body()["lanes"].as_array().unwrap().clone();
        assert!(lanes.iter().any(|lane| *lane == json!({"id": "tasks"})));
    });
}

#[test]
fn a_scope_lane_in_the_middle_of_a_catch_up_starts_whole_after_a_refetch() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1], None),
            lane_done("tasks", 1, 1),
            ids_page("tasks-ids", &[1]),
            lane_done("tasks-ids", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        // The catch-up writes a page and then fails, so the lane keeps its
        // resume point; the listing names task 2, shared meanwhile.
        let mut catch_up = tasks_and_ids();
        catch_up.lanes[0]["passStartedAt"] = json!("2026-11-02T00:00:00.000Z");
        let mut run = start(&mut engine, &catch_up).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1], Some("c1")),
            json!({"type": "laneError", "lane": "tasks", "message": "timed out"}),
            ids_page("tasks-ids", &[1, 2]),
            lane_done("tasks-ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert!(run.finish(0.0).unwrap().refetch);
        let tasks = lane_state(&engine, "tasks").await;
        assert_eq!(
            (
                tasks.watermark,
                tasks.completed_at,
                tasks.resume,
                tasks.pass_started_at
            ),
            (None, None, None, None)
        );

        // The next run starts the lane whole instead of resuming the catch-up.
        let run = engine.sync_begin(&tasks_and_ids().args, 0.0).await.unwrap();
        let lanes = run.request_body()["lanes"].as_array().unwrap().clone();
        assert!(lanes.iter().any(|lane| *lane == json!({"id": "tasks"})));
    });
}

#[test]
fn a_listing_of_scopes_listed_whole_every_run_never_sends_them_back() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let plan = || {
            args(vec![
                lane(
                    "tasks",
                    TASKS,
                    "soup",
                    json!({"kind": "hydrate", "members": true}),
                ),
                lane(
                    "tasks-ids",
                    TASK_IDS,
                    "soup",
                    json!({"kind": "membership", "scopes": ["tasks"], "refetch": false}),
                ),
            ])
        };
        let mut run = start(&mut engine, &plan()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1, 3], None),
            lane_done("tasks", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        // Task 2 is listed but no scope lane delivered it; task 3 is gone.
        let mut run = start(&mut engine, &plan()).await;
        let stream = ndjson(&[
            ids_page("tasks-ids", &[1, 2]),
            lane_done("tasks-ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert!(!run.finish(0.0).unwrap().refetch);
        assert_eq!(
            lane_state(&engine, "tasks").await.watermark.as_deref(),
            Some(PASS)
        );
        // Unlisted members are still deleted.
        assert_eq!(
            present(&engine, &[task_key(1), task_key(3)]).await,
            [true, false]
        );
    });
}

#[test]
fn a_scope_lane_still_in_its_first_pass_keeps_the_others_catching_up() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let plan = args(vec![
            lane(
                "recent",
                TASKS,
                "soup",
                json!({"kind": "hydrate", "members": true}),
            ),
            lane(
                "rest",
                TASKS,
                "soup",
                json!({"kind": "hydrate", "members": true}),
            ),
            lane(
                "ids",
                TASK_IDS,
                "soup",
                json!({"kind": "membership", "scopes": ["recent", "rest"], "refetch": true}),
            ),
        ]);
        let mut run = start(&mut engine, &plan).await;
        // `recent` completes capped; `rest` has not run yet.
        let stream = ndjson(&[
            soup_page("recent", 0, &[1], None),
            lane_done_capped("recent", 1, 1),
            ids_page("ids", &[1, 2]),
            lane_done("ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert_eq!(
            lane_state(&engine, "recent").await.watermark.as_deref(),
            Some(PASS)
        );
    });
}

#[test]
fn records_a_permission_change_retires_come_back_whole_on_the_next_run() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let granted = engine.current_authority("session").await.unwrap();
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1], None),
            lane_done("tasks", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        // A denial retires the records the lane fetched, then access returns.
        engine
            .transition_authority(
                "session",
                granted.generation,
                "team:denied".into(),
                true,
                |_, _| {},
            )
            .await
            .unwrap();

        // The next run asks for the lane whole, not for changes since it
        // completed, so the unchanged record comes back.
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        assert_eq!(run.request_body()["lanes"], json!([]));
        let stream = ndjson(&[soup_page("tasks", 0, &[1], None), lane_done("tasks", 1, 1)]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert_eq!(present(&engine, &[task_key(1)]).await, [true]);
    });
}

#[test]
fn a_deleted_record_listed_again_sends_its_scope_lanes_back() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1, 2], None),
            lane_done("tasks", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        // The server deleted task 2 from the cache; it was restored since.
        engine.delete_keys(&[task_key(2)]).await.unwrap();
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            ids_page("tasks-ids", &[1, 2]),
            lane_done("tasks-ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert!(run.finish(0.0).unwrap().refetch);
        assert_eq!(lane_state(&engine, "tasks").await.watermark, None);
    });
}

/// Completes `tasks` with task 1 (watermark [`PASS`]), then lists `listed`
/// in a run whose catch-up delivers nothing, and returns whether that run
/// sends `tasks` back.
async fn listing_refetches(listed: Json) -> bool {
    let mut engine = Engine::new(InMemoryStorage::new());
    let mut run = start(&mut engine, &tasks_and_ids()).await;
    let stream = ndjson(&[
        soup_page("tasks", 0, &[1], None),
        lane_done("tasks", 1, 1),
        end("complete"),
    ]);
    run_stream(&mut engine, &mut run, &stream).await.unwrap();

    let mut run = start(&mut engine, &tasks_and_ids()).await;
    let stream = ndjson(&[
        soup_page("tasks", 0, &[], None),
        lane_done("tasks", 1, 0),
        listed,
        lane_done("tasks-ids", 1, 2),
        end("complete"),
    ]);
    run_stream(&mut engine, &mut run, &stream).await.unwrap();
    let refetch = run.finish(0.0).unwrap().refetch;
    let watermark = lane_state(&engine, "tasks").await.watermark;
    assert_eq!(watermark.is_none(), refetch);
    refetch
}

#[test]
fn a_record_created_after_the_scope_pass_started_waits_for_the_catch_up() {
    block_on(async {
        // Task 2 was created after `tasks` started its pass ([`PASS`]), so
        // that pass could not hold it; the next catch-up brings it.
        let listed = ids_page_created(
            "tasks-ids",
            &[
                (1, "2026-10-01T00:00:00.000Z"),
                (2, "2026-11-01T00:00:00.000Z"),
            ],
        );
        assert!(!listing_refetches(listed).await);
    });
}

#[test]
fn an_old_record_newly_shared_sends_the_scopes_back() {
    block_on(async {
        // Task 2 existed before the pass started, but the pass did not
        // deliver it: it was shared with the viewer since.
        let listed = ids_page_created(
            "tasks-ids",
            &[
                (1, "2026-10-01T00:00:00.000Z"),
                (2, "2026-10-31T23:59:59.999Z"),
            ],
        );
        assert!(listing_refetches(listed).await);
    });
}

#[test]
fn a_listed_record_of_unknown_age_sends_the_scopes_back() {
    block_on(async {
        assert!(listing_refetches(ids_page("tasks-ids", &[1, 2])).await);
        let listed = ids_page_created(
            "tasks-ids",
            &[(1, "2026-10-01T00:00:00.000Z"), (2, "yesterday")],
        );
        assert!(listing_refetches(listed).await);
    });
}

#[test]
fn a_record_created_between_two_scope_passes_sends_them_back() {
    block_on(async {
        // `tasks-details` started its last pass a day after `tasks`. Task 2
        // was created between the two: `tasks` will catch it up, but
        // `tasks-details` read before it existed and its next catch-up
        // starts after it, so the listing still sends both lanes back.
        const DETAILS_PASS: &str = "2026-11-02T00:00:00.000Z";
        let mut details = lane(
            "tasks-details",
            TASKS,
            "soup",
            json!({"kind": "hydrate", "members": true}),
        );
        details["passStartedAt"] = json!(DETAILS_PASS);
        let plan = args(vec![
            lane(
                "tasks",
                TASKS,
                "soup",
                json!({"kind": "hydrate", "members": true}),
            ),
            details,
            lane(
                "tasks-ids",
                TASK_IDS,
                "soup",
                json!({
                    "kind": "membership",
                    "scopes": ["tasks", "tasks-details"],
                    "refetch": true
                }),
            ),
        ]);
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut run = start(&mut engine, &plan).await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1], None),
            lane_done("tasks", 1, 1),
            soup_page("tasks-details", 0, &[1], None),
            lane_done("tasks-details", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        let mut run = start(&mut engine, &plan).await;
        let stream = ndjson(&[
            ids_page_created(
                "tasks-ids",
                &[
                    (1, "2026-10-01T00:00:00.000Z"),
                    (2, "2026-11-01T12:00:00.000Z"),
                ],
            ),
            lane_done("tasks-ids", 1, 2),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert!(run.finish(0.0).unwrap().refetch);
    });
}

/// The plan before any listing scoped `tasks`: its pages recorded no members.
fn tasks_before_the_listing() -> Plan {
    args(vec![lane(
        "tasks",
        TASKS,
        "soup",
        json!({"kind": "hydrate", "members": false}),
    )])
}

/// Caches tasks 1 and 2 as a build before the listing did: no members.
async fn cached_before_the_listing() -> Engine<InMemoryStorage> {
    let mut engine = Engine::new(InMemoryStorage::new());
    let mut run = start(&mut engine, &tasks_before_the_listing()).await;
    let stream = ndjson(&[
        soup_page("tasks", 0, &[1, 2], None),
        lane_done("tasks", 1, 2),
        end("complete"),
    ]);
    run_stream(&mut engine, &mut run, &stream).await.unwrap();
    engine
}

/// Runs the listing naming task 1 alone, its laneDone saying `reason`, and
/// returns what it judged.
async fn list_task_one(engine: &mut Engine<InMemoryStorage>, reason: &str) -> Option<SyncJudgment> {
    let mut run = start(engine, &tasks_and_ids()).await;
    let mut done = lane_done("tasks-ids", 1, 1);
    done["reason"] = json!(reason);
    let stream = ndjson(&[
        lane_done("tasks", 0, 0),
        ids_page("tasks-ids", &[1]),
        done,
        end("complete"),
    ]);
    run_stream_with(engine, &mut run, &stream, &Judging::default())
        .await
        .unwrap();
    run.finish(0.0)
        .unwrap()
        .lanes
        .into_iter()
        .find_map(|lane| lane.judgment)
}

#[test]
fn a_record_cached_before_its_listing_existed_leaves_when_the_listing_omits_it() {
    block_on(async {
        // Task 2 is no longer the viewer's before any whole pass recorded
        // it: the catch-up brings nothing and the listing names task 1 alone.
        let mut engine = cached_before_the_listing().await;
        assert_eq!(
            list_task_one(&mut engine, "complete").await,
            Some(SyncJudgment {
                judged: 2,
                kept_listed: 1,
                deleted: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(
            present(&engine, &[task_key(1), task_key(2)]).await,
            [true, false]
        );
    });
}

#[test]
fn a_listing_cut_short_judges_nothing_and_a_complete_one_judges_once() {
    block_on(async {
        let mut engine = cached_before_the_listing().await;
        assert_eq!(list_task_one(&mut engine, "maxItems").await, None);
        assert_eq!(present(&engine, &[task_key(2)]).await, [true]);
        assert!(list_task_one(&mut engine, "complete").await.is_some());

        // A record a later read caches is left to its own removal.
        let mut run = start(&mut engine, &tasks_before_the_listing()).await;
        let stream = ndjson(&[soup_page("tasks", 0, &[3], None), lane_done("tasks", 1, 1)]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert_eq!(list_task_one(&mut engine, "complete").await, None);
        assert_eq!(present(&engine, &[task_key(3)]).await, [true]);
    });
}

#[test]
fn a_record_a_confirmed_edit_fenced_is_kept_and_counted() {
    block_on(async {
        let mut engine = cached_before_the_listing().await;
        engine.fence_sync_records([&task_key(2)]);
        assert_eq!(
            list_task_one(&mut engine, "complete").await,
            Some(SyncJudgment {
                judged: 2,
                kept_listed: 1,
                kept_fenced: 1,
                ..SyncJudgment::default()
            })
        );
        assert_eq!(present(&engine, &[task_key(2)]).await, [true]);
    });
}

#[test]
fn a_host_that_does_not_judge_a_listing_leaves_it_to_judge_later() {
    block_on(async {
        let mut engine = cached_before_the_listing().await;
        let mut run = start(&mut engine, &tasks_and_ids()).await;
        let stream = ndjson(&[
            lane_done("tasks", 0, 0),
            ids_page("tasks-ids", &[1]),
            lane_done("tasks-ids", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert_eq!(present(&engine, &[task_key(2)]).await, [true]);
        assert!(list_task_one(&mut engine, "complete").await.is_some());
        assert_eq!(present(&engine, &[task_key(2)]).await, [false]);
    });
}
