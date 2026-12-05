use super::*;

#[tokio::test(start_paused = true)]
async fn backfill_traces_each_note_phase_and_marks_page_errors() {
    use tracing_subscriber::{
        Layer, filter::dynamic_filter_fn, layer::SubscriberExt, registry::LookupSpan,
    };

    #[derive(Clone, Default)]
    struct BackfillTrace {
        children: Arc<Mutex<Vec<&'static str>>>,
        page_errors: Arc<Mutex<Vec<String>>>,
        call_ids: Arc<Mutex<Vec<String>>>,
    }

    impl<S: tracing::Subscriber + for<'a> LookupSpan<'a>> tracing_subscriber::Layer<S>
        for BackfillTrace
    {
        fn on_new_span(
            &self,
            _: &tracing::span::Attributes<'_>,
            id: &tracing::Id,
            ctx: tracing_subscriber::layer::Context<'_, S>,
        ) {
            let span = ctx.span(id).unwrap();
            if span.name().starts_with("granola.backfill_")
                && span
                    .parent()
                    .is_some_and(|parent| parent.name() == "granola.backfill_page")
            {
                self.children.lock().unwrap().push(span.name());
            }
        }

        fn on_record(
            &self,
            id: &tracing::Id,
            values: &tracing::span::Record<'_>,
            ctx: tracing_subscriber::layer::Context<'_, S>,
        ) {
            let span = ctx.span(id).unwrap();
            values.record(
                &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| match (
                    span.name(),
                    field.name(),
                ) {
                    ("granola.backfill_page", "otel.status_code") => {
                        self.page_errors.lock().unwrap().push(format!("{value:?}"))
                    }
                    ("granola.backfill_ingest_note", "call_id") => {
                        self.call_ids.lock().unwrap().push(format!("{value:?}"))
                    }
                    _ => {}
                },
            );
        }
    }

    let trace = BackfillTrace::default();
    let test_thread = std::thread::current().id();
    // Tracing caches callsite interest process-wide. Use a global dispatcher
    // during parallel tests and record spans only from this test's thread.
    let subscriber = tracing_subscriber::registry().with(trace.clone().with_filter(
        dynamic_filter_fn(move |_, _| std::thread::current().id() == test_thread),
    ));
    tracing::subscriber::set_global_default(subscriber).unwrap();
    let (_, _, service) = scripted(vec![
        page(&["not_aaaaaaaaaaaaaa", "not_bbbbbbbbbbbbbb"], None),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        (500, json!({"code": "INTERNAL_ERROR"})),
    ]);

    assert!(service.backfill().await.unwrap());

    assert_eq!(
        *trace.children.lock().unwrap(),
        [
            "granola.backfill_claim",
            "granola.backfill_flag",
            "granola.backfill_list",
            "granola.backfill_fetch_note",
            "granola.backfill_ingest_note",
            "granola.backfill_fetch_note",
            "granola.backfill_finish",
        ]
    );
    assert_eq!(*trace.page_errors.lock().unwrap(), ["\"ERROR\""]);
    {
        let call_ids = trace.call_ids.lock().unwrap();
        assert_eq!(call_ids.len(), 1);
        assert!(Uuid::parse_str(&call_ids[0]).is_ok());
    }

    trace.page_errors.lock().unwrap().clear();
    let (_, _, mut service) = scripted(vec![
        page(&["not_aaaaaaaaaaaaaa"], None),
        (500, json!({"code": "INTERNAL_ERROR"})),
    ]);
    service.repo.fail_backfill_finish = true;
    assert!(service.backfill().await.is_err());
    assert_eq!(*trace.page_errors.lock().unwrap(), ["\"ERROR\""]);

    for (failure, responses) in [
        ("listing", vec![(500, json!({"code": "INTERNAL_ERROR"}))]),
        (
            "note",
            vec![
                page(&["not_aaaaaaaaaaaaaa"], None),
                (500, json!({"code": "INTERNAL_ERROR"})),
            ],
        ),
    ] {
        trace.page_errors.lock().unwrap().clear();
        let (_, _, mut service) = scripted(responses);
        let started = Arc::new(tokio::sync::Notify::new());
        service.repo.stalled_backfill_finish = Some(started.clone());
        let (result, ()) = tokio::join!(
            tokio::time::timeout(std::time::Duration::from_secs(300), service.backfill()),
            async {
                tokio::time::timeout(std::time::Duration::from_secs(10), started.notified())
                    .await
                    .expect("backfill did not reach the stalled finish");
            },
        );
        assert!(
            result.is_err(),
            "finish should time out after a {failure} failure"
        );
        assert_eq!(
            *trace.page_errors.lock().unwrap(),
            ["\"ERROR\""],
            "timing out during finish lost the {failure} error"
        );
    }
}
