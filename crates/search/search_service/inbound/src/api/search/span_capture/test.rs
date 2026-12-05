use super::SpanFields;

/// Opens a span that records which thread asked for it. Its callsite is used by
/// no other test, so the first call in a test process registers it.
#[tracing::instrument(skip_all, fields(caller = caller))]
fn race_probe(caller: &'static str) {}

/// Another thread, with no subscriber, reaches a callsite first; the capturing
/// thread then opens the same span and must see it, and nothing the other
/// thread opens, before or after, reaches the capture.
///
/// Run alone in a fresh process (`--exact --test-threads=1`), so the capture is
/// the only live dispatcher when the other thread registers the callsite.
#[test]
fn a_capture_sees_its_own_span_after_another_thread_reached_the_callsite_first() {
    let (fields, _guard) = SpanFields::install();

    // The other thread is the first to reach the callsite, and finishes first.
    std::thread::scope(|scope| {
        scope
            .spawn(|| race_probe("other"))
            .join()
            .expect("the other thread runs to the end");
    });

    race_probe("capturing");

    // The other thread opens the span again after the capturing thread did.
    std::thread::scope(|scope| {
        scope
            .spawn(|| race_probe("other"))
            .join()
            .expect("the other thread runs to the end");
    });

    let spans = fields.0.lock().expect("span fields lock poisoned");
    let probe = spans
        .get("race_probe")
        .expect("the capturing thread's span was recorded");
    assert_eq!(
        probe.get("caller").map(String::as_str),
        Some("capturing"),
        "only the capturing thread's span reaches the capture"
    );
}
