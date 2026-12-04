//! How a run reaches the network: the request, reading ahead, stalls,
//! stops, failures and the run slot.

use super::*;

#[test]
fn failures_keep_written_pages_and_report_progress() {
    let handle = engine();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().extend([
        (401, Vec::new()),
        // Closed after one page, without laneDone or end.
        (
            200,
            vec![Chunk::Bytes(ndjson(&[soup_page(
                "tasks",
                0,
                &[1, 2],
                Some("c1"),
            )]))],
        ),
    ]);
    let runs = runs_with(&opener);
    let plan = args();

    let (_, publish) = recorder();
    let outcome = block_on(runs.start(handle.downgrade(), plan.clone(), publish, None));
    let wire = serde_json::to_value(&outcome).unwrap();
    assert_eq!(wire["ok"], false);
    assert_eq!(wire["failure"], json!({"kind": "http", "status": 401}));
    // Nothing was declared: the server answered before its first line.
    assert_eq!(wire["partial"]["lanes"], json!([]));

    let (_, publish) = recorder();
    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));
    let SyncRunOutcome::Failed {
        failure: SyncFailure::Stream { message, class },
        partial: Some(partial),
    } = outcome
    else {
        panic!("expected an interrupted stream, got {outcome:?}");
    };
    assert_eq!(message, "stream closed without an end frame");
    assert_eq!(class, Some(SyncStreamFailureClass::Truncated));
    assert_eq!(partial.lanes[0].pages, 1);
    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!(state[0].resume, Some(json!({"cursor": "c1"})));
    assert_eq!(state[0].completed_at, None);
}

#[test]
fn a_body_that_goes_silent_is_given_up_as_stalled_keeping_written_pages() {
    let handle = engine();
    let opener = Arc::new(FakeOpener::default());
    let (reached_tx, _reached_rx) = oneshot::channel();
    opener.responses.lock().unwrap().push_back((
        200,
        vec![
            Chunk::Bytes(ndjson(&[soup_page("tasks", 0, &[1, 2], Some("c1"))])),
            Chunk::Stall(reached_tx),
        ],
    ));
    let mut runs = runs_with(&opener);
    runs.limits.stall_timeout = Duration::from_millis(50);
    let plan = args();

    let (_, publish) = recorder();
    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));
    assert_eq!(
        serde_json::to_value(&outcome).unwrap()["failure"],
        json!({"kind": "stalled"})
    );
    let SyncRunOutcome::Failed {
        failure: SyncFailure::Stalled,
        partial: Some(partial),
    } = outcome
    else {
        panic!("expected a stalled stream, got {outcome:?}");
    };
    assert_eq!(partial.lanes[0].pages, 1);
    // The connection is closed and the written page is the resume point.
    assert_eq!(opener.bodies.dropped(), 1);
    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!(state[0].resume, Some(json!({"cursor": "c1"})));
}

#[test]
fn a_request_that_never_answers_is_given_up_as_stalled() {
    let handle = engine();
    let opener = Arc::new(FakeOpener {
        silent: true,
        ..FakeOpener::default()
    });
    let mut runs = runs_with(&opener);
    runs.limits.stall_timeout = Duration::from_millis(50);
    let plan = args();

    let (_, publish) = recorder();
    let outcome = block_on(runs.start(handle.downgrade(), plan.clone(), publish, None));
    assert!(matches!(
        outcome,
        SyncRunOutcome::Failed {
            failure: SyncFailure::Stalled,
            ..
        }
    ));
    // The slot is free: the next run starts instead of answering busy.
    let (_, publish) = recorder();
    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));
    assert!(matches!(
        outcome,
        SyncRunOutcome::Failed {
            failure: SyncFailure::Stalled,
            ..
        }
    ));
}

#[test]
fn stop_ends_a_waiting_run_while_reads_proceed_between_pages() {
    let handle = engine();
    let (reached_tx, reached_rx) = oneshot::channel();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().extend([
        (
            200,
            vec![
                Chunk::Bytes(ndjson(&[soup_page("tasks", 0, &[1, 2], Some("c1"))])),
                Chunk::Stall(reached_tx),
            ],
        ),
        (200, vec![Chunk::Bytes(ndjson(&[end()]))]),
    ]);
    let runs = Arc::new(runs_with(&opener));
    let plan = args();
    let (written_tx, written_rx) = std::sync::mpsc::channel();
    let running = tauri::async_runtime::spawn({
        let (runs, weak, plan) = (runs.clone(), handle.downgrade(), plan.clone());
        async move {
            // The `lane` line publishes first; only the page's publication
            // means it was written.
            runs.start(
                weak,
                plan,
                move |publication| {
                    if matches!(publication, SyncPublication::Hydrated(_)) {
                        let _ = written_tx.send(());
                    }
                },
                None,
            )
            .await
        }
    });
    // The reader waits for more bytes and the first page is written.
    block_on(reached_rx).unwrap();
    written_rx.recv_timeout(WAIT).unwrap();

    // The run waits for bytes without holding the engine.
    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!(state[0].pages, 1);
    assert_eq!(
        block_on(runs.start(handle.downgrade(), plan.clone(), |_| {}, None)),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Busy,
            partial: None
        }
    );

    block_on(runs.stop());
    let outcome = block_on(running).unwrap();
    let SyncRunOutcome::Failed {
        failure: SyncFailure::Aborted,
        partial: Some(partial),
    } = outcome
    else {
        panic!("expected an aborted run, got {outcome:?}");
    };
    assert_eq!(partial.lanes[0].pages, 1);
    // Stopping closed the connection.
    assert_eq!(opener.bodies.dropped(), 1);
    // Stopping frees the slot.
    assert!(matches!(
        block_on(runs.start(handle.downgrade(), plan, |_| {}, None)),
        SyncRunOutcome::Completed(_)
    ));
}

#[test]
fn stop_reaches_a_run_that_is_still_reading_its_saved_state() {
    let handle = engine();
    let opener = Arc::new(FakeOpener::default());
    opener
        .responses
        .lock()
        .unwrap()
        .push_back((200, vec![Chunk::Bytes(ndjson(&[end()]))]));
    let runs = runs_with(&opener);
    let plan = args();
    // A command holds the engine, so the run waits to read its saved state.
    let (held_tx, held_rx) = oneshot::channel();
    let (release_tx, release_rx) = oneshot::channel();
    let holding = tauri::async_runtime::spawn({
        let handle = handle.clone();
        async move { handle.hold(held_tx, release_rx).await }
    });
    block_on(held_rx).unwrap();
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    let mut starting = Box::pin(runs.start(handle.downgrade(), plan.clone(), |_| {}, None));
    assert!(starting.as_mut().poll(&mut context).is_pending());

    // The starting run already holds the slot.
    assert_eq!(
        block_on(runs.start(handle.downgrade(), plan, |_| {}, None)),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Busy,
            partial: None
        }
    );

    // A stop reaches it and waits for it to end.
    let mut stopping = Box::pin(runs.stop());
    assert!(stopping.as_mut().poll(&mut context).is_pending());
    release_tx.send(()).unwrap();
    block_on(stopping);
    assert!(matches!(
        block_on(starting),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Aborted,
            ..
        }
    ));
    // It never opened the stream.
    assert!(opener.requests.lock().unwrap().is_empty());
    block_on(holding).unwrap();
}

#[test]
fn a_run_that_cannot_start_frees_the_slot() {
    let opener = Arc::new(FakeOpener::default());
    opener
        .responses
        .lock()
        .unwrap()
        .push_back((200, vec![Chunk::Bytes(ndjson(&[end()]))]));
    let runs = runs_with(&opener);
    // The cache was shut down: the run cannot read its saved state.
    let closed = engine().downgrade();

    assert_eq!(
        block_on(runs.start(closed, args(), |_| {}, None)),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Aborted,
            partial: None
        }
    );

    let handle = engine();
    assert!(matches!(
        block_on(runs.start(handle.downgrade(), args(), |_| {}, None)),
        SyncRunOutcome::Completed(_)
    ));
}

#[test]
fn a_run_that_panics_frees_the_slot_and_reports_a_failure() {
    let opener = Arc::new(FakeOpener {
        panics: true.into(),
        ..FakeOpener::default()
    });
    opener
        .responses
        .lock()
        .unwrap()
        .push_back((200, vec![Chunk::Bytes(ndjson(&[end()]))]));
    let runs = runs_with(&opener);
    let handle = engine();

    assert!(matches!(
        block_on(runs.start(handle.downgrade(), args(), |_| {}, None)),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Write { .. },
            partial: None
        }
    ));
    // The next start is not refused as busy.
    assert!(matches!(
        block_on(runs.start(handle.downgrade(), args(), |_| {}, None)),
        SyncRunOutcome::Completed(_)
    ));
}

#[test]
fn the_body_is_read_ahead_while_pages_are_written() {
    let handle = engine();
    let (read_all_tx, read_all_rx) = std::sync::mpsc::channel();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![
            Chunk::Bytes(ndjson(&[soup_page("tasks", 0, &[1, 2], Some("c1"))])),
            Chunk::Bytes(ndjson(&[soup_page("tasks", 1, &[3, 4], Some("c2"))])),
            Chunk::Bytes(ndjson(&[soup_page("tasks", 2, &[5], None)])),
            Chunk::Bytes(ndjson(&[lane_done("tasks", 3, 5), end()])),
            Chunk::Signal(read_all_tx),
        ],
    ));
    let runs = SyncRuns {
        limits: Limits {
            publish_interval: Duration::ZERO,
            ..Limits::default()
        },
        ..SyncRuns::default()
    };
    runs.install_opener(opener.clone());
    // Publishing the first page waits for the reader to reach the end of the
    // body; a read-then-write loop would never get there.
    let (published, publish) = recorder_waiting(move || {
        read_all_rx
            .recv_timeout(WAIT)
            .expect("the body is read while the first page is written");
    });
    let plan = args();

    let outcome = block_on(runs.start(handle.downgrade(), plan, publish, None));

    assert!(
        matches!(outcome, SyncRunOutcome::Completed(_)),
        "{outcome:?}"
    );
    assert_eq!(published.lock().unwrap().len(), 6);
    assert_eq!(opener.bodies.dropped(), 1);
    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!((state[0].pages, state[0].items), (3, 5));
}

#[test]
fn read_ahead_stops_at_the_byte_budget_until_a_chunk_is_applied() {
    let log = BodyLog::default();
    let body = FakeBody {
        chunks: VecDeque::from([
            Chunk::Bytes(b"first".to_vec()),
            Chunk::Bytes(b"second".to_vec()),
            Chunk::Bytes(b"third".to_vec()),
        ]),
        log: log.clone(),
    };
    let (chunks_tx, mut chunks) = mpsc::unbounded_channel();
    // The read timeout needs a runtime's timer; the test polls by hand.
    let runtime = tauri::async_runtime::handle();
    let _entered = runtime.inner().enter();
    let limits = Limits {
        read_ahead_bytes: 5,
        ..Limits::default()
    };
    let mut reader = Box::pin(read_ahead(
        Box::new(body),
        limits,
        CancellationToken::new(),
        chunks_tx,
    ));
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());

    // The first chunk fills the budget: the reader reads the second and
    // waits for room to hand it over.
    assert!(reader.as_mut().poll(&mut context).is_pending());
    assert_eq!(log.reads(), 2);
    let first = chunks.try_recv().unwrap().unwrap();
    assert_eq!(first.bytes, b"first");
    assert!(chunks.try_recv().is_err());
    assert!(reader.as_mut().poll(&mut context).is_pending());
    assert_eq!(log.reads(), 2);

    // Applying the first chunk returns its budget: the second goes over and
    // the reader reads on, until the second fills the budget in turn.
    drop(first);
    assert!(reader.as_mut().poll(&mut context).is_pending());
    assert_eq!(log.reads(), 3);
    assert_eq!(chunks.try_recv().unwrap().unwrap().bytes, b"second");
    assert!(chunks.try_recv().is_err());
}

#[test]
fn a_broken_frame_closes_the_connection_and_keeps_the_resume_point() {
    let handle = engine();
    let (reached_tx, _reached_rx) = oneshot::channel();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![
            Chunk::Bytes(ndjson(&[soup_page("tasks", 0, &[1, 2], Some("c1"))])),
            Chunk::Bytes(b"{\"type\":\"page\"}\n".to_vec()),
            Chunk::Stall(reached_tx),
        ],
    ));
    let runs = runs_with(&opener);
    let plan = args();

    let outcome = block_on(runs.start(handle.downgrade(), plan, |_| {}, None));

    let SyncRunOutcome::Failed {
        failure: SyncFailure::Stream { message, class },
        partial: Some(partial),
    } = outcome
    else {
        panic!("expected a stream failure, got {outcome:?}");
    };
    assert!(message.starts_with("invalid frame"), "{message}");
    assert_eq!(class, Some(SyncStreamFailureClass::Decode));
    assert_eq!(partial.lanes[0].pages, 1);
    // The reader was waiting on the server; failing closed the connection.
    assert_eq!(opener.bodies.dropped(), 1);
    let state = block_on(handle.sync_lane_states()).unwrap();
    assert_eq!(state[0].resume, Some(json!({"cursor": "c1"})));
}

#[test]
fn cache_shutdown_stops_the_run_and_still_closes_storage() {
    let handle = engine();
    let weak = handle.downgrade();
    let (reached_tx, reached_rx) = oneshot::channel();
    let opener = Arc::new(FakeOpener::default());
    opener.responses.lock().unwrap().push_back((
        200,
        vec![
            Chunk::Bytes(ndjson(&[soup_page("tasks", 0, &[1], Some("c1"))])),
            Chunk::Stall(reached_tx),
        ],
    ));
    let state = Arc::new(crate::CacheState {
        cache: std::sync::Mutex::new(crate::CacheSlot {
            initialized: Some(crate::InitializedCache {
                scope: "scope-1".to_owned(),
                handle,
                webview_clients: Default::default(),
                any_untracked_client: false,
            }),
            retired_clients: Default::default(),
        }),
        sync: runs_with(&opener),
    });
    let plan = args();
    let running = tauri::async_runtime::spawn({
        let state = state.clone();
        async move { state.sync.start(weak, plan, |_| {}, None).await }
    });
    block_on(reached_rx).unwrap();

    // The desktop installer requires this to close the database.
    state.shutdown().unwrap();
    assert!(matches!(
        block_on(running).unwrap(),
        SyncRunOutcome::Failed {
            failure: SyncFailure::Aborted,
            ..
        }
    ));
}

#[test]
fn a_host_without_an_opener_cannot_stream() {
    let handle = engine();
    let plan = args();
    let outcome = block_on(SyncRuns::default().start(handle.downgrade(), plan, |_| {}, None));
    assert_eq!(
        serde_json::to_value(&outcome).unwrap(),
        json!({"ok": false, "failure": {"kind": "unsupported"}})
    );
}
