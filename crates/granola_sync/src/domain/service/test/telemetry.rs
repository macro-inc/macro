use super::*;

#[tokio::test(start_paused = true)]
async fn backfill_traces_each_note_phase_and_marks_page_errors() {
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::{layer::SubscriberExt, registry::LookupSpan};

    #[derive(Clone, Default)]
    struct BackfillTrace {
        children: Arc<Mutex<Vec<&'static str>>>,
        page_errors: Arc<Mutex<Vec<String>>>,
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
            if matches!(
                span.name(),
                "granola.backfill_fetch_note" | "granola.backfill_ingest_note"
            ) && span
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
            if ctx.span(id).unwrap().name() == "granola.backfill_page" {
                values.record(
                    &mut |field: &tracing::field::Field, value: &dyn std::fmt::Debug| {
                        if field.name() == "otel.status_code" {
                            self.page_errors.lock().unwrap().push(format!("{value:?}"));
                        }
                    },
                );
            }
        }
    }

    let trace = BackfillTrace::default();
    let subscriber = tracing_subscriber::registry().with(trace.clone());
    let (_, _, service) = scripted(vec![
        page(&["not_aaaaaaaaaaaaaa", "not_bbbbbbbbbbbbbb"], None),
        note("not_aaaaaaaaaaaaaa"),
        no_transcript(),
        (500, json!({"code": "INTERNAL_ERROR"})),
    ]);

    assert!(
        service
            .backfill()
            .with_subscriber(subscriber)
            .await
            .unwrap()
    );

    assert_eq!(
        *trace.children.lock().unwrap(),
        [
            "granola.backfill_fetch_note",
            "granola.backfill_ingest_note",
            "granola.backfill_fetch_note"
        ]
    );
    assert_eq!(*trace.page_errors.lock().unwrap(), ["\"ERROR\""]);
}
