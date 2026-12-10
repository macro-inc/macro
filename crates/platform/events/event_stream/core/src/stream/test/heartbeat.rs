//! The consumer's heartbeats reach every stream.

use super::*;

/// Every stream hears a heartbeat, whatever its filters.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_reaches_every_stream_whatever_its_filters() {
    let (harness, reader) = readable();
    let other = user("other@example.com");
    let mut reader_stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();
    let mut unreader_stream = harness
        .open(
            person(&other),
            WebhookScope::User,
            filter(&["message.posted"]),
            None,
        )
        .await
        .unwrap();

    harness.fan_out.heartbeat();

    assert_eq!(
        reader_stream.next_event_name().await.as_deref(),
        Some("heartbeat")
    );
    assert_eq!(
        unreader_stream.next_event_name().await.as_deref(),
        Some("heartbeat")
    );
    assert_eq!(reader_stream.next_event_name().await, None);
}

/// A heartbeat says every event consumed before it was considered: it
/// arrives after them.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_arrives_after_the_events_before_it() {
    let (harness, reader) = readable();
    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();

    harness.publish(doc_event("document.updated")).await;
    harness.fan_out.heartbeat();

    assert_eq!(
        stream.next_event_name().await.as_deref(),
        Some("document.updated")
    );
    assert_eq!(stream.next_event_name().await.as_deref(), Some("heartbeat"));
}

/// A heartbeat is a sign of life now, never replayed to a resuming stream.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_is_never_replayed() {
    let (harness, reader) = readable();
    let first = harness.publish(doc_event("document.updated")).await;
    harness.fan_out.heartbeat();
    harness.publish(doc_event("document.updated")).await;

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(first),
        )
        .await
        .unwrap();

    assert_eq!(
        stream.next_event_name().await.as_deref(),
        Some("document.updated")
    );
    assert_eq!(stream.next_event_name().await, None);
}
