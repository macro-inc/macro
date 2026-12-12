use super::*;
use tokio::sync::Notify;

#[tokio::test]
async fn a_cursor_cycle_across_three_claims_ends_the_traversal() {
    let (_, _, service) = scripted(vec![
        page(&[], Some("A")),
        page(&[], Some("B")),
        page(&[], Some("A")),
    ]);
    for _ in 0..3 {
        assert!(service.backfill().await.unwrap());
    }
    assert_eq!(
        service.repo.steps.lock().unwrap().last(),
        Some(&BackfillStep::GaveUp(GiveUpReason::RepeatedCursor))
    );
}

#[tokio::test]
async fn repeated_server_errors_after_progress_do_not_replay_history() {
    let (fake, _, service) = scripted(vec![
        page(&[], Some("A")),
        page(&[], Some("B")),
        (500, json!({"code":"INTERNAL_ERROR"})),
        (500, json!({"code":"INTERNAL_ERROR"})),
        (500, json!({"code":"INTERNAL_ERROR"})),
        (500, json!({"code":"INTERNAL_ERROR"})),
        (500, json!({"code":"INTERNAL_ERROR"})),
    ]);
    for _ in 0..7 {
        assert!(service.backfill().await.unwrap());
    }
    assert!(service.repo.backfill.lock().unwrap().done);
    assert_eq!(fake.api_calls().len(), 7);
}

#[tokio::test(start_paused = true)]
async fn a_stalled_note_leaves_the_next_note_eligible() {
    let (_, calls, service) = scripted_with(
        vec![
            response(
                200,
                page(&["not_aaaaaaaaaaaaaa", "not_bbbbbbbbbbbbbb"], None).1,
            ),
            response(200, note("not_bbbbbbbbbbbbbb").1),
            response(404, json!({"code":"NOT_FOUND"})),
        ],
        true,
        |api| {
            Slow(
                api,
                std::time::Duration::from_secs(180),
                Some("not_aaaaaaaaaaaaaa"),
            )
        },
    );
    assert!(service.backfill().await.unwrap());
    assert_eq!(imported_ids(&calls), ["not_bbbbbbbbbbbbbb"]);
}

#[tokio::test(start_paused = true)]
async fn a_late_pacing_wake_leaves_the_note_unattempted() {
    let listed = Arc::new(Notify::new());
    let (fake, calls, service) = scripted_with(
        vec![
            response(200, page(&["not_aaaaaaaaaaaaaa"], None).1),
            response(200, note("not_aaaaaaaaaaaaaa").1),
            response(404, json!({"code":"NOT_FOUND"})),
        ],
        true,
        |api| SignaledGranola {
            api,
            listed: Some(listed.clone()),
            held_fetch: None,
        },
    );
    let (backfill, ()) = tokio::join!(service.backfill(), async {
        tokio::time::timeout(std::time::Duration::from_secs(10), listed.notified())
            .await
            .expect("backfill did not list notes");
        // The joined backfill has reached its pacing timer after returning the list.
        assert_eq!(fake.api_calls().len(), 1);
        tokio::time::advance(BACKFILL_PAGE_BUDGET + std::time::Duration::from_secs(1)).await;
    });

    assert!(backfill.unwrap());
    assert_eq!(fake.api_calls().len(), 1);
    assert!(imported_ids(&calls).is_empty());
    assert!(
        service
            .repo
            .backfill
            .lock()
            .unwrap()
            .note_failures
            .is_empty()
    );
    assert_eq!(
        service.repo.steps.lock().unwrap().last(),
        Some(&BackfillStep::Retry)
    );
}

#[tokio::test(start_paused = true)]
async fn stopping_between_fetch_and_admission_prevents_the_call_import() {
    let fetched = Arc::new(Notify::new());
    let resume = Arc::new(Notify::new());
    let (_, calls, service) = scripted_with(
        vec![
            response(200, page(&["not_aaaaaaaaaaaaaa"], None).1),
            response(200, note("not_aaaaaaaaaaaaaa").1),
            response(404, json!({"code":"NOT_FOUND"})),
        ],
        true,
        |api| SignaledGranola {
            api,
            listed: None,
            held_fetch: Some(HeldFetch {
                fetched: fetched.clone(),
                resume: resume.clone(),
            }),
        },
    );
    let connection_id = service.repo.connections.lock().unwrap()[0].id;
    let (backfill, ()) = tokio::join!(service.backfill(), async {
        tokio::time::timeout(std::time::Duration::from_secs(10), fetched.notified())
            .await
            .expect("backfill did not fetch the note");
        service.repo.stop(connection_id).await.unwrap();
        resume.notify_one();
    });

    let error = backfill.unwrap_err();
    assert!(
        error
            .downcast_current_context::<LostBackfillLease>()
            .is_some()
    );
    assert!(imported_ids(&calls).is_empty());
}

struct SignaledGranola<G> {
    api: G,
    listed: Option<Arc<Notify>>,
    held_fetch: Option<HeldFetch>,
}

struct HeldFetch {
    fetched: Arc<Notify>,
    resume: Arc<Notify>,
}

#[async_trait]
impl<G: Granola> Granola for SignaledGranola<G> {
    async fn register(
        &self,
        connection: &Connection,
        url: &str,
        scope: Scope,
    ) -> Result<Registration> {
        self.api.register(connection, url, scope).await
    }
    async fn unregister(&self, connection: &Connection) -> Result<()> {
        self.api.unregister(connection).await
    }
    async fn meeting(
        &self,
        connection: &Connection,
        note: &NoteId,
    ) -> Result<Option<ImportedCall>> {
        let result = self.api.meeting(connection, note).await;
        if let Some(held) = &self.held_fetch {
            held.fetched.notify_one();
            held.resume.notified().await;
        }
        result
    }
    async fn notes(&self, connection: &Connection, cursor: Option<&str>) -> Result<NotesPage> {
        let result = self.api.notes(connection, cursor).await;
        if let Some(listed) = &self.listed {
            listed.notify_one();
        }
        result
    }
}

#[tokio::test]
async fn a_throttled_webhook_keeps_the_provider_delay() {
    let mut throttled = response(429, Value::Null);
    throttled
        .headers
        .insert(http::header::RETRY_AFTER, "7200".parse().unwrap());
    let (_, _, service) = scripted_with(vec![throttled], true, |api| api);
    service.repo.events.lock().unwrap().push(Event {
        event_id: macro_uuid::generate_uuid_v7(),
        event_type: EventType::Generated,
        note_id: NoteId("not_aaaaaaaaaaaaaa".into()),
        occurred_at: chrono::Utc::now(),
    });
    assert!(service.tick().await.unwrap());
    assert_eq!(
        *service.repo.webhook_outcomes.lock().unwrap(),
        [EventOutcome::Throttled(std::time::Duration::from_secs(
            7200
        ))]
    );
}

#[tokio::test]
async fn a_failing_webhook_event_is_given_up_after_its_last_attempt() {
    let failing = || response(500, Value::Null);
    let (_, _, service) = scripted_with(vec![failing(), failing()], true, |api| api);
    let queue = |attempts: i32| {
        *service.repo.event_attempts.lock().unwrap() = attempts;
        service.repo.events.lock().unwrap().push(Event {
            event_id: macro_uuid::generate_uuid_v7(),
            event_type: EventType::Generated,
            note_id: NoteId("not_aaaaaaaaaaaaaa".into()),
            occurred_at: chrono::Utc::now(),
        });
    };
    queue(MAX_EVENT_ATTEMPTS - 1);
    assert!(service.tick().await.unwrap());
    queue(MAX_EVENT_ATTEMPTS);
    assert!(service.tick().await.unwrap());
    assert_eq!(
        *service.repo.webhook_outcomes.lock().unwrap(),
        [EventOutcome::Retry, EventOutcome::GaveUp]
    );
}
