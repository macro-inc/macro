//! What a run publishes to webviews for each applied frame.

use super::*;

#[test]
fn a_run_writes_every_page_natively_and_publishes_it_like_hydration() {
    let handle = engine();
    let stream = ndjson(&[
        soup_page("tasks", 0, &[1, 2], Some("c1")),
        soup_page("tasks", 1, &[3], None),
        lane_done("tasks", 2, 3),
        end(),
    ]);
    // Split inside a line: frames decode across chunk boundaries.
    let (first, rest) = stream.split_at(41);
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![Chunk::Bytes(first.to_vec()), Chunk::Bytes(rest.to_vec())],
    ));
    let runs = runs_with(&opener);
    let (published, publish) = recorder();
    let plan = args();

    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));

    let SyncRunOutcome::Completed(result) = &outcome else {
        panic!("expected a completed run, got {outcome:?}");
    };
    assert_eq!(result.bytes, stream.len() as u64);
    assert_eq!(result.lanes.len(), 1);
    assert_eq!((result.lanes[0].pages, result.lanes[0].items), (2, 3));
    assert!(result.lanes[0].done);
    let wire = serde_json::to_value(&outcome).unwrap();
    assert_eq!(wire["ok"], true);
    assert_eq!(wire["result"]["reason"], "complete");
    assert_eq!(wire["result"]["lanes"][0]["id"], "tasks");

    // The `lane` line, both pages, `laneDone` and `end`.
    assert_eq!(
        *published.lock().unwrap(),
        [
            "recorded",
            "hydrated advanced=true reset=false",
            "hydrated advanced=true reset=false",
            "recorded",
            "recorded",
        ]
    );

    let requests = opener.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, URL);
    assert_eq!(
        requests[0].headers,
        [
            ("x-macro-mail-cache-profile".to_owned(), "v5".to_owned()),
            ("content-type".to_owned(), "application/json".to_owned()),
            ("accept".to_owned(), "application/x-ndjson".to_owned()),
        ]
    );
    let body: Json = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body,
        json!({
            "protocol": cache_core::sync::SYNC_PROTOCOL,
            "pass": "first",
            "lanes": [],
            "queries": {"SyncTasks": TASKS, "SyncTaskIds": TASK_IDS, "SoupBackfillTasks": BACKFILL},
        })
    );

    // Every page's records are in the native cache.
    let records = block_on(handle.read_records_by_keys(
        "fragment Task on GraphqlSoupDocument { id name }".to_owned(),
        "Task".to_owned(),
        vec![task_key(1), task_key(3)],
    ))
    .unwrap();
    assert_eq!(
        records
            .records
            .iter()
            .map(|selected| selected.record.clone())
            .collect::<Vec<_>>(),
        [
            json!({"id": id(1), "name": "task 1"}),
            json!({"id": id(3), "name": "task 3"}),
        ]
    );

    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!(state.len(), 1);
    assert_eq!((state[0].pages, state[0].items), (2, 3));
    assert_eq!(state[0].watermark.as_deref(), Some(PASS));
    assert!(state[0].completed_at.is_some());
    assert_eq!(state[0].resume, None);
}

#[test]
fn a_membership_lane_deletes_members_the_server_no_longer_lists() {
    let handle = engine();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().extend([
        (
            200,
            vec![Chunk::Bytes(ndjson(&[
                soup_page("tasks", 0, &[1, 2, 3], None),
                lane_done("tasks", 1, 3),
                end(),
            ]))],
        ),
        (
            200,
            vec![Chunk::Bytes(ndjson(&[
                soup_page("tasks-ids", 0, &[1, 3], None),
                lane_done("tasks-ids", 1, 2),
                end(),
            ]))],
        ),
    ]);
    let runs = runs_with(&opener);
    let (_, publish) = recorder();
    let hydrate = args();
    assert!(matches!(
        block_on(runs.start(handle.downgrade(), hydrate, publish, None)),
        SyncRunOutcome::Completed(_)
    ));

    let (published, publish) = recorder();
    let listing = args();
    let outcome = block_on(runs.start(handle.downgrade(), listing, publish, None));

    assert!(
        matches!(outcome, SyncRunOutcome::Completed(_)),
        "{outcome:?}"
    );
    assert_eq!(
        *published.lock().unwrap(),
        ["recorded", "recorded", "deleted", "recorded"]
    );
    let records = block_on(handle.read_records_by_keys(
        "fragment Task on GraphqlSoupDocument { id }".to_owned(),
        "Task".to_owned(),
        vec![task_key(1), task_key(2), task_key(3)],
    ))
    .unwrap();
    let kept = records
        .records
        .iter()
        .map(|selected| selected.record["id"].clone())
        .collect::<Vec<_>>();
    assert_eq!(kept, [json!(id(1)), json!(id(3))]);
}

#[test]
fn a_page_for_another_account_ends_the_run_without_switching_the_cache() {
    let handle = engine();
    block_on(handle.write(crate::engine::WriteRequest {
        origin_op_id: None,
        registration: None,
        query: "{ user { id } }".to_owned(),
        operation_name: None,
        variables: serde_json::Map::new(),
        data: json!({"user": {"id": "viewer"}}),
        identity: Some("viewer".to_owned()),
        channel_commit: None,
    }))
    .unwrap();
    let before = block_on(handle.current_authority("profile")).unwrap();
    let (events, received) = std::sync::mpsc::channel();
    let handle = handle.with_authority_listener("profile".to_owned(), move |authority| {
        events.send(authority.clone()).unwrap();
    });
    let mut page = soup_page("tasks", 0, &[1], None);
    page["response"]["data"]["user"]["id"] = json!("replacement");
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![Chunk::Bytes(ndjson(&[
            page,
            lane_done("tasks", 1, 1),
            end(),
        ]))],
    ));
    let runs = runs_with(&opener);
    let (published, publish) = recorder();

    let outcome = block_on(runs.start(handle.downgrade(), args(), publish, None));

    // The page is from a stale run: it stops, as on a stop.
    assert!(
        matches!(
            outcome,
            SyncRunOutcome::Failed {
                failure: SyncFailure::Aborted,
                ..
            }
        ),
        "{outcome:?}"
    );
    assert!(received.try_recv().is_err());
    assert_eq!(
        block_on(handle.current_authority("profile")).unwrap(),
        before
    );
    assert!(
        published
            .lock()
            .unwrap()
            .iter()
            .all(|publication| !publication.starts_with("hydrated")),
        "{published:?}"
    );
}

#[test]
fn a_failed_page_write_refreshes_every_view_before_the_run_fails() {
    let handle = engine();
    // A row the projections cannot read, on a lane that needs them complete.
    let mut unprojectable = soup_page("backfill", 0, &[3], None);
    unprojectable["response"]["data"]["user"]["soup"]["items"][0]["ownerId"] = json!(7);
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![Chunk::Bytes(ndjson(&[
            soup_page("tasks", 0, &[1, 2], Some("c1")),
            unprojectable,
        ]))],
    ));
    let runs = SyncRuns {
        limits: Limits {
            publish_interval: Duration::MAX,
            ..Limits::default()
        },
        ..SyncRuns::default()
    };
    runs.install_opener(opener.clone());
    let (published, publish) = recorder();

    let outcome = block_on(runs.start(handle.downgrade(), args(), publish, None));

    assert!(
        matches!(
            outcome,
            SyncRunOutcome::Failed {
                failure: SyncFailure::Write { .. },
                ..
            }
        ),
        "{outcome:?}"
    );
    assert_eq!(
        *published.lock().unwrap(),
        [
            "recorded",
            "hydrated advanced=true reset=false",
            "recorded",
            "write failed"
        ]
    );
}

#[test]
fn hydrated_pages_coalesce_into_one_publication_per_interval() {
    let handle = engine();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![Chunk::Bytes(ndjson(&[
            soup_page("tasks", 0, &[1, 2], Some("c1")),
            soup_page("tasks", 1, &[3, 4], Some("c2")),
            soup_page("tasks", 2, &[5], None),
            lane_done("tasks", 3, 5),
            end(),
        ]))],
    ));
    // Only the first page publishes on its own; the rest wait for a frame that
    // is not a page (or the end of the run).
    let runs = SyncRuns {
        limits: Limits {
            publish_interval: Duration::MAX,
            ..Limits::default()
        },
        ..SyncRuns::default()
    };
    runs.install_opener(opener.clone());
    let published = Arc::new(std::sync::Mutex::new(Vec::new()));
    let publish = {
        let published = published.clone();
        move |publication: SyncPublication| {
            let entry = match publication {
                SyncPublication::Hydrated(HydratedPages { write, .. }) => {
                    format!("hydrated {}", write.revision)
                }
                other => describe(other),
            };
            published.lock().unwrap().push(entry);
        }
    };
    let plan = args();

    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));

    assert!(
        matches!(outcome, SyncRunOutcome::Completed(_)),
        "{outcome:?}"
    );
    let published = published.lock().unwrap().clone();
    assert_eq!(published.len(), 5, "{published:?}");
    // The `lane` line comes first.
    assert_eq!(published[0], "recorded");
    let published = &published[1..];
    assert!(published[0].starts_with("hydrated "));
    // The merged publication carries the last page's revision.
    let revision = |entry: &str| {
        entry
            .strip_prefix("hydrated ")
            .and_then(|revision| revision.parse::<u64>().ok())
            .unwrap()
    };
    assert_eq!(revision(&published[1]), revision(&published[0]) + 2);
    assert_eq!(&published[2..], ["recorded", "recorded"]);
}

#[test]
fn a_held_back_page_publishes_when_its_interval_ends_without_more_bytes() {
    let handle = engine();
    let (reached_tx, reached_rx) = oneshot::channel();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![
            Chunk::Bytes(ndjson(&[
                soup_page("tasks", 0, &[1, 2], Some("c1")),
                soup_page("tasks", 1, &[3, 4], Some("c2")),
            ])),
            Chunk::Stall(reached_tx),
        ],
    ));
    // The first page publishes at once; the second, written right after it,
    // waits for the interval.
    let runs = Arc::new(SyncRuns {
        limits: Limits {
            publish_interval: Duration::from_millis(100),
            ..Limits::default()
        },
        ..SyncRuns::default()
    });
    runs.install_opener(opener.clone());
    let (hydrated_tx, hydrated_rx) = std::sync::mpsc::channel();
    let running = tauri::async_runtime::spawn({
        let (runs, weak, plan) = (runs.clone(), handle.downgrade(), args());
        async move {
            runs.start(
                weak,
                plan,
                move |publication| {
                    if let SyncPublication::Hydrated(HydratedPages { write, .. }) = publication {
                        let _ = hydrated_tx.send(write.revision.parse::<u64>().unwrap());
                    }
                },
                None,
            )
            .await
        }
    });
    block_on(reached_rx).unwrap();

    // Both pages publish while the server sends nothing more.
    let first = hydrated_rx.recv_timeout(WAIT).unwrap();
    let second = hydrated_rx.recv_timeout(WAIT).unwrap();
    assert_eq!(second, first + 1);

    block_on(runs.stop());
    assert!(matches!(
        block_on(running).unwrap(),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Aborted,
            ..
        }
    ));
}

#[test]
fn hydrated_pages_carry_the_authority_generation_they_were_written_under() {
    let handle = engine();
    let authority = block_on(handle.current_authority("profile")).unwrap();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![Chunk::Bytes(ndjson(&[
            soup_page("tasks", 0, &[1], None),
            lane_done("tasks", 1, 1),
            end(),
        ]))],
    ));
    let runs = runs_with(&opener);
    let generations = Arc::new(std::sync::Mutex::new(Vec::new()));
    let sink = generations.clone();

    let outcome = block_on(runs.start(
        handle.downgrade(),
        args(),
        move |publication| {
            if let SyncPublication::Hydrated(pages) = publication {
                sink.lock().unwrap().push(pages.authority_generation);
            }
        },
        None,
    ));

    assert!(
        matches!(outcome, SyncRunOutcome::Completed(_)),
        "{outcome:?}"
    );
    // Webviews of this generation take the pages' search hints.
    assert_eq!(*generations.lock().unwrap(), [Some(authority.generation)]);
}

#[test]
fn a_completed_calendar_window_publishes_like_a_calendar_commit() {
    const OCCURRENCES: &str = "query SyncCalendar($input: CalendarRangeInput!) { user { id calendarOccurrences(input: $input) { nodes { __typename id eventId linkId isCancelled } hasNextPage endCursor watermark { linkId seq } } } }";
    let handle = engine();
    let lines = [
        json!({
            "type": "lane", "lane": "calendar-1", "operationName": "SyncCalendar",
            "paging": "calendar", "passStartedAt": PASS,
            "kind": {"kind": "calendar", "coverage": [{"kind": "timed", "start": 0, "end": 86_400_000}]},
        }),
        json!({
            "type": "page", "lane": "calendar-1", "variables": {"input": {}},
            "response": {"data": {"user": {"id": "viewer", "calendarOccurrences": {
                "nodes": [], "hasNextPage": false, "endCursor": null,
                "watermark": [{"linkId": "l1", "seq": "3"}],
            }}}},
            "resume": null,
        }),
        json!({"type": "laneDone", "lane": "calendar-1", "reason": "complete"}),
        end(),
    ];
    let stream = lines
        .iter()
        .flat_map(|line| {
            let mut bytes = serde_json::to_vec(line).unwrap();
            bytes.push(b'\n');
            bytes
        })
        .collect::<Vec<_>>();
    let opener = Arc::new(FakeOpener::default());
    opener
        .responses
        .lock()
        .unwrap()
        .push_back((200, vec![Chunk::Bytes(stream)]));
    let runs = runs_with(&opener);
    let (published, publish) = recorder();
    let mut plan = args();
    plan.queries
        .insert("SyncCalendar".to_owned(), OCCURRENCES.to_owned());

    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));

    assert!(
        matches!(outcome, SyncRunOutcome::Completed(_)),
        "{outcome:?}"
    );
    assert!(
        published
            .lock()
            .unwrap()
            .iter()
            .any(|publication| publication == "calendar"),
        "{published:?}"
    );
}
