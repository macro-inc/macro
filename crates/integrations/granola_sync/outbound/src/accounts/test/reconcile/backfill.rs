use super::*;

#[tokio::test(start_paused = true)]
async fn backfill_imports_history_page_by_page_without_deleted_or_private_notes() {
    let (fake, calls, service) = scripted(vec![
        (
            200,
            json!({"notes": [listed("not_aaaaaaaaaaaaaa"), deleted("not_bbbbbbbbbbbbbb")],
                "hasMore": true, "cursor": "page-2"}),
        ),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        page(&["not_cccccccccccccc"], None),
        note("not_cccccccccccccc"),
        no_transcript(),
    ]);
    let namespace = service.repo.connections.lock().unwrap()[0].namespace;

    assert!(service.backfill().await.unwrap());
    assert!(service.backfill().await.unwrap());
    assert!(!service.backfill().await.unwrap());

    assert_eq!(
        imported_ids(&calls),
        vec!["not_aaaaaaaaaaaaaa", "not_cccccccccccccc"]
    );
    for call in calls.0.lock().unwrap().iter() {
        assert_eq!(call.source.namespace, namespace.to_string());
        assert_eq!(call.source.provider, CallProvider::Granola);
        assert_eq!(call.source.object_type, "note");
        assert!(
            !json!(call.source.metadata)
                .to_string()
                .contains("Private scratch note")
        );
    }
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![next("page-2", vec![]), done(vec![])]
    );
    let urls: Vec<String> = fake.api_calls().into_iter().map(|c| c.url).collect();
    assert!(urls.iter().all(|url| !url.contains("not_bbbbbbbbbbbbbb")));
    assert!(urls[3].ends_with("/notes?page_size=10&cursor=page-2"));
}

#[tokio::test(start_paused = true)]
async fn a_failed_page_is_retried_from_its_saved_cursor() {
    let (fake, calls, service) = scripted(vec![
        page(&["not_aaaaaaaaaaaaaa"], Some("page-2")),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        (500, json!({"code": "INTERNAL_ERROR"})),
        page(&["not_cccccccccccccc"], None),
        note("not_cccccccccccccc"),
        no_transcript(),
    ]);

    for _ in 0..3 {
        assert!(service.backfill().await.unwrap());
    }

    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![
            next("page-2", vec![]),
            BackfillStep::RetryListing,
            done(vec![])
        ]
    );
    assert_eq!(
        imported_ids(&calls),
        vec!["not_aaaaaaaaaaaaaa", "not_cccccccccccccc"]
    );
    let lists: Vec<String> = fake
        .api_calls()
        .into_iter()
        .map(|c| c.url)
        .filter(|url| url.contains("/notes?"))
        .collect();
    assert_eq!(lists.len(), 3);
    assert!(lists[0].ends_with("/notes?page_size=10"));
    assert!(lists[1].ends_with("&cursor=page-2"));
    assert!(lists[2].ends_with("&cursor=page-2"));
}

/// A note that fails to fetch holds the page back for a retry, until the
/// last attempt, when the rest of history is not blocked on it.
#[tokio::test(start_paused = true)]
async fn a_note_that_keeps_failing_is_skipped_only_on_the_last_attempt() {
    let responses = || {
        vec![
            page(&["not_aaaaaaaaaaaaaa", "not_cccccccccccccc"], None),
            (500, json!({"code": "INTERNAL_ERROR"})),
            note("not_cccccccccccccc"),
            no_transcript(),
        ]
    };
    let (_, calls, service) = scripted(responses());
    assert!(service.backfill().await.unwrap());
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Retry]
    );
    assert_eq!(imported_ids(&calls), vec!["not_cccccccccccccc"]);

    let (_, calls, service) = scripted(responses());
    service.repo.backfill.lock().unwrap().note_failures.insert(
        "not_aaaaaaaaaaaaaa".into(),
        NoteFailure {
            attempts: 4,
            reason: SkipReason::FetchFailed,
        },
    );
    assert!(service.backfill().await.unwrap());
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![done(vec![skip(
            "not_aaaaaaaaaaaaaa",
            SkipReason::FetchFailed
        )])]
    );
    assert_eq!(imported_ids(&calls), vec!["not_cccccccccccccc"]);
}

/// Backfill and webhook delivery import a note under one source identity,
/// so whichever lands second updates the same call instead of adding one.
#[tokio::test(start_paused = true)]
async fn backfill_and_webhook_import_a_note_as_the_same_call() {
    let (_, calls, service) = scripted(vec![
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        page(&["not_aaaaaaaaaaaaaa"], None),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
    ]);
    service.repo.events.lock().unwrap().push(Event {
        event_id: macro_uuid::generate_uuid_v7(),
        event_type: EventType::Generated,
        note_id: NoteId("not_aaaaaaaaaaaaaa".into()),
        occurred_at: chrono::Utc::now(),
    });

    assert!(service.tick().await.unwrap());
    assert!(service.backfill().await.unwrap());

    let calls = calls.0.lock().unwrap();
    assert_eq!(calls.len(), 2);
    let identity = |call: &ImportedCall| {
        (
            call.source.user_id.clone(),
            call.source.namespace.clone(),
            call.source.provider,
            call.source.object_type.clone(),
            call.source.external_id.as_ref().to_owned(),
        )
    };
    assert_eq!(identity(&calls[0]), identity(&calls[1]));
}

/// Without API access to Granola, backfill calls nothing and imports nothing.
#[tokio::test(start_paused = true)]
async fn backfill_without_api_access_imports_nothing() {
    let flagged = user("a");
    let fake = FakeConnectors::new()
        .with_connect_app("granola", false)
        .with_macro_connect_enabled(&flagged)
        .with_connection(&flagged, FakeConnection::app("granola"));
    let connectors = Arc::new(fake.build());
    let calls = Arc::new(RecordedCalls::default());
    let service = Service {
        repo: FakeRepo::syncing(flagged),
        granola: GranolaApi(connectors.clone()),
        accounts: ConnectedAccounts(connectors),
        verifier: AcceptAll,
        calls: calls.clone(),
        backfill_rollout: Arc::new(Rollout(true)),
        public_url: "https://macro.example.com".to_owned(),
    };

    assert!(service.backfill().await.unwrap());

    assert!(fake.api_calls().is_empty());
    assert!(calls.0.lock().unwrap().is_empty());
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Retry]
    );
}

/// Rate limiting is not a failing note: the page stops, waits, and keeps
/// its attempts, so no note is skipped because Granola throttled the key.
#[tokio::test(start_paused = true)]
async fn a_rate_limited_page_waits_without_skipping_notes() {
    let (fake, calls, service) = scripted(vec![
        page(
            &[
                "not_aaaaaaaaaaaaaa",
                "not_cccccccccccccc",
                "not_dddddddddddddd",
            ],
            None,
        ),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        (429, json!({"code": "RATE_LIMITED"})),
    ]);
    service.repo.backfill.lock().unwrap().attempts = BACKFILL_PAGE_ATTEMPTS - 1;

    assert!(service.backfill().await.unwrap());

    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Throttled(std::time::Duration::from_secs(60))]
    );
    assert_eq!(
        service.repo.backfill.lock().unwrap().attempts,
        BACKFILL_PAGE_ATTEMPTS - 1
    );
    assert_eq!(imported_ids(&calls), vec!["not_aaaaaaaaaaaaaa"]);
    // The page stopped at the throttled note instead of fetching the rest.
    assert_eq!(fake.api_calls().len(), 4);

    let (_, calls, service) = scripted(vec![(429, json!({"code": "RATE_LIMITED"}))]);
    assert!(service.backfill().await.unwrap());
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Throttled(std::time::Duration::from_secs(60))]
    );
    assert!(calls.0.lock().unwrap().is_empty());
}

/// Backfill is off unless the user is opted in: nothing reaches Granola.
#[tokio::test(start_paused = true)]
async fn backfill_waits_for_the_user_to_be_opted_in() {
    let (fake, calls, service) = scripted_with(
        vec![response(200, page(&["not_aaaaaaaaaaaaaa"], None).1)],
        false,
        |api| api,
    );

    assert!(service.backfill().await.unwrap());

    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Deferred]
    );
    assert!(fake.api_calls().is_empty());
    assert!(calls.0.lock().unwrap().is_empty());
}

/// A rate-limited page waits as long as Granola's `Retry-After` asks.
#[tokio::test(start_paused = true)]
async fn a_throttled_page_waits_as_long_as_granola_asks() {
    let mut limited = response(429, json!({"code": "RATE_LIMITED"}));
    limited.headers.insert(
        http::header::RETRY_AFTER,
        http::HeaderValue::from_static("120"),
    );
    let (_, _, service) = scripted_with(vec![limited], true, |api| api);

    assert!(service.backfill().await.unwrap());

    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::Throttled(std::time::Duration::from_secs(120))]
    );
}

/// A listing that hands back the cursor it was given would repeat the same
/// page forever; it is a failed page, and after the page's last attempt the
/// backfill gives up for good.
#[tokio::test(start_paused = true)]
async fn a_repeated_listing_cursor_gives_up() {
    let (_, _, service) = scripted(vec![page(&[], Some("page-2"))]);
    service.repo.backfill.lock().unwrap().cursor = Some("page-2".into());
    assert!(service.backfill().await.unwrap());
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        vec![BackfillStep::GaveUp(GiveUpReason::RepeatedCursor)]
    );
}

#[tokio::test]
async fn a_confirmed_invalid_cursor_restarts_only_once() {
    let (fake, _, service) = scripted(vec![
        page(&[], Some("old")),
        (
            400,
            json!({"code":"VALIDATION_ERROR","details":[{"field":"cursor","issue":"Invalid cursor"}]}),
        ),
        page(&[], Some("new")),
        (
            400,
            json!({"code":"VALIDATION_ERROR","details":[{"field":"cursor","issue":"Invalid cursor"}]}),
        ),
    ]);
    for _ in 0..4 {
        assert!(service.backfill().await.unwrap());
    }
    assert_eq!(
        *service.repo.steps.lock().unwrap(),
        [
            next("old", vec![]),
            BackfillStep::RestartListing,
            next("new", vec![]),
            BackfillStep::GaveUp(GiveUpReason::InvalidCursor)
        ]
    );
    assert!(fake.api_calls()[2].url.ends_with("/notes?page_size=10"));
}

/// A page too slow for one attempt resumes on the next where it stopped:
/// notes an earlier attempt imported are not fetched again.
#[tokio::test(start_paused = true)]
async fn a_slow_page_resumes_where_its_last_attempt_stopped() {
    let ids = [
        "not_aaaaaaaaaaaaaa",
        "not_bbbbbbbbbbbbbb",
        "not_cccccccccccccc",
        "not_dddddddddddddd",
        "not_eeeeeeeeeeeeee",
        "not_ffffffffffffff",
        "not_gggggggggggggg",
        "not_hhhhhhhhhhhhhh",
    ];
    let listing = || response(200, page(&ids, None).1);
    let mut responses = vec![listing()];
    for id in &ids[..6] {
        responses.extend([
            response(200, note(id).1),
            response(404, json!({"code":"NOT_FOUND"})),
        ]);
    }
    responses.push(listing());
    for id in &ids[6..] {
        responses.extend([
            response(200, note(id).1),
            response(404, json!({"code":"NOT_FOUND"})),
        ]);
    }
    let (_, calls, service) = scripted_with(responses, true, |api| {
        Slow(api, std::time::Duration::from_secs(19), None)
    });
    assert!(service.backfill().await.unwrap());
    assert_eq!(imported_ids(&calls), &ids[..6]);
    assert!(
        service
            .repo
            .backfill
            .lock()
            .unwrap()
            .note_failures
            .is_empty()
    );
    assert!(service.backfill().await.unwrap());
    assert_eq!(imported_ids(&calls), ids);
    assert_eq!(
        service.repo.steps.lock().unwrap().last(),
        Some(&done(vec![]))
    );
}
