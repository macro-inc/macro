//! Writer heartbeats on the log become heartbeats on every stream.

use super::*;
use std::time::Duration;

fn heartbeat() -> LogRecord {
    LogRecord::heartbeat()
}

/// Every stream hears a heartbeat, flagged or not, whatever its filters.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_reaches_every_stream_whatever_its_filters() {
    let (harness, reader) = flagged();
    let other = user("other@example.com");
    let mut flagged_stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();
    let mut unflagged_stream = harness
        .open(
            person(&other),
            WebhookScope::User,
            filter(&["message.posted"]),
            None,
        )
        .await
        .unwrap();

    harness.publish(heartbeat()).await;

    assert_eq!(
        flagged_stream.next_event_name().await.as_deref(),
        Some("heartbeat")
    );
    assert_eq!(
        unflagged_stream.next_event_name().await.as_deref(),
        Some("heartbeat")
    );
    assert_eq!(flagged_stream.next_event_name().await, None);
}

/// A heartbeat says every event appended before it was considered: it
/// arrives after them.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_arrives_after_the_events_before_it() {
    let (harness, reader) = flagged();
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
    harness.publish(heartbeat()).await;

    assert_eq!(
        stream.next_event_name().await.as_deref(),
        Some("document.updated")
    );
    assert_eq!(stream.next_event_name().await.as_deref(), Some("heartbeat"));
}

/// Several writers each append one per interval; streams hear at most one
/// per half interval.
#[tokio::test(start_paused = true)]
async fn heartbeats_from_several_writers_reach_a_stream_once() {
    let (harness, reader) = flagged();
    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();

    harness.publish(heartbeat()).await;
    harness.publish(heartbeat()).await;
    assert_eq!(stream.next_event_name().await.as_deref(), Some("heartbeat"));
    assert_eq!(stream.next_event_name().await, None);

    tokio::time::advance(Duration::from_secs(10)).await;
    harness.publish(heartbeat()).await;
    assert_eq!(stream.next_event_name().await.as_deref(), Some("heartbeat"));
}

/// A heartbeat is a sign of life now, never replayed to a resuming stream.
#[tokio::test(start_paused = true)]
async fn a_heartbeat_is_never_replayed() {
    let (harness, reader) = flagged();
    let first = harness.publish(doc_event("document.updated")).await;
    harness.publish(heartbeat()).await;
    harness.publish(doc_event("document.updated")).await;

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(first.to_string()),
        )
        .await
        .unwrap();

    assert_eq!(
        stream.next_event_name().await.as_deref(),
        Some("document.updated")
    );
    assert_eq!(stream.next_event_name().await, None);
}
