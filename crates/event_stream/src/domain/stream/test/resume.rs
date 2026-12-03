//! `resume=true` with a `Last-Event-ID`, on any stream: replay by mint time
//! from the log, never refused, and a resuming stream closes when it lags.

use super::*;
use crate::domain::models::NormalizedEvent;
use crate::domain::stream::{REQUESTED_REPLAY_WINDOW, RESUME_LOOKBACK, Resume};
use uuid::Uuid;

fn now_ms() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap()
}

fn uuid_at(ms: u64) -> Uuid {
    Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        ms / 1_000,
        u32::try_from(ms % 1_000).unwrap() * 1_000_000,
    ))
}

/// A document event minted at `ms`.
fn minted(ms: u64) -> NormalizedEvent {
    NormalizedEvent {
        event_id: uuid_at(ms).to_string(),
        ..event("document.updated", "document", DOC)
    }
}

fn record(event: NormalizedEvent) -> LogRecord {
    public(event, entity(EntityType::Document, DOC))
}

fn at(ms: u64) -> Cursor {
    Cursor { ms, seq: 0 }
}

/// A harness whose unflagged `reader` can read `DOC`.
fn unflagged() -> (Harness, macro_user_id::user_id::MacroUserIdStr<'static>) {
    let harness = Harness::default();
    let reader = user("reader@example.com");
    harness
        .access
        .grant(EntityType::Document, DOC, reader.as_ref());
    (harness, reader)
}

async fn ids(stream: &mut Opened) -> Vec<String> {
    let mut ids = Vec::new();
    while let Some(item) = stream.next_now().await {
        match item {
            StreamItem::Event { id, .. } => ids.push(id),
            StreamItem::Heartbeat => {}
            StreamItem::Control(control) => ids.push(format!("control:{}", control.name())),
        }
    }
    ids
}

async fn resume(
    harness: &Harness,
    reader: &macro_user_id::user_id::MacroUserIdStr<'static>,
    last_event_id: &str,
) -> Opened {
    harness
        .open_resuming(
            person(reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(Resume::Requested(last_event_id.to_owned())),
        )
        .await
        .expect("a resume is never refused")
}

/// An unflagged stream resumed from an event id replays what was minted from
/// a few seconds before it on, never the event itself, with broker event ids
/// as SSE ids; then it goes live without repeating what it replayed.
#[tokio::test(start_paused = true)]
async fn an_unflagged_stream_asked_to_resume_replays_around_its_event_id() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let lookback = u64::try_from(RESUME_LOOKBACK.as_millis()).unwrap();
    let old = minted(t0 - 60_000);
    let seen = minted(t0 - 10_000);
    let close_before = minted(t0 - 10_000 - lookback + 1_000);
    let after = minted(t0 - 2_000);
    for (ms, event) in [
        (t0 - 60_000, &old),
        (t0 - 10_000, &seen),
        (t0 - 9_000, &close_before),
        (t0 - 2_000, &after),
    ] {
        harness.log.push(at(ms), record(event.clone()));
    }

    let mut stream = resume(&harness, &reader, &seen.event_id).await;
    let live = minted(t0 + 1_000);
    // The tail can still hand out an entry the replay read.
    harness
        .fan_out
        .deliver(crate::domain::models::LogEntry {
            cursor: at(t0 - 2_000),
            record: record(after.clone()),
            span: tracing::Span::none(),
        })
        .await;
    harness
        .publish_at(at(t0 + 1_000), record(live.clone()), tracing::Span::none())
        .await;

    assert_eq!(
        ids(&mut stream).await,
        vec![close_before.event_id, after.event_id, live.event_id]
    );
}

/// A floor minted from a timestamp names no event: everything retained from
/// a few seconds before it on is replayed.
#[tokio::test(start_paused = true)]
async fn a_floor_minted_from_a_timestamp_replays_what_followed_it() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let before = minted(t0 - 40_000);
    let after = minted(t0 - 20_000);
    harness.log.push(at(t0 - 40_000), record(before));
    harness.log.push(at(t0 - 20_000), record(after.clone()));

    let mut stream = resume(&harness, &reader, &uuid_at(t0 - 30_000).to_string()).await;

    assert_eq!(ids(&mut stream).await, vec![after.event_id]);
}

/// Writers append partitions in their own order, so replay goes by when an
/// event was minted, not where it sits in the log.
#[tokio::test(start_paused = true)]
async fn replay_goes_by_mint_time_not_log_order() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let seen = minted(t0 - 10_000);
    // Appended after the cursor's event, but minted long before it.
    let late_old = minted(t0 - 60_000);
    // Appended before the cursor's event, but minted after it.
    let early_new = minted(t0 - 8_000);
    harness.log.push(at(t0 - 9_500), record(early_new.clone()));
    harness.log.push(at(t0 - 9_000), record(seen.clone()));
    harness.log.push(at(t0 - 5_000), record(late_old));

    let mut stream = resume(&harness, &reader, &seen.event_id).await;

    assert_eq!(ids(&mut stream).await, vec![early_new.event_id]);
}

/// Replayed events pass the same filters and access checks as live ones.
#[tokio::test(start_paused = true)]
async fn replayed_events_pass_the_same_access_checks() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let hidden = NormalizedEvent {
        entity_id: "other-doc".to_owned(),
        ..minted(t0 - 2_000)
    };
    harness.log.push(
        at(t0 - 2_000),
        public(hidden, entity(EntityType::Document, "other-doc")),
    );

    let mut stream = resume(&harness, &reader, &uuid_at(t0 - 10_000).to_string()).await;

    assert!(ids(&mut stream).await.is_empty());
}

/// An id this service cannot read opens the stream live, never refused.
#[tokio::test(start_paused = true)]
async fn an_unreadable_last_event_id_opens_the_stream_live() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    harness.log.push(at(t0 - 1_000), record(minted(t0 - 1_000)));

    for unreadable in ["not-an-id", "00000000-0000-4000-8000-000000000000", "1-0"] {
        let mut stream = resume(&harness, &reader, unreadable).await;
        assert!(ids(&mut stream).await.is_empty(), "{unreadable}");
    }
}

/// Without `resume=true` an unflagged stream ignores `Last-Event-ID`, as a
/// browser `EventSource` reconnecting always did.
#[tokio::test(start_paused = true)]
async fn without_resume_an_unflagged_stream_starts_live() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let earlier = minted(t0 - 1_000);
    harness.log.push(at(t0 - 1_000), record(earlier));

    let mut stream = harness
        .open_resuming(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(Resume::LastEventId(uuid_at(t0 - 10_000).to_string())),
        )
        .await
        .unwrap();

    assert!(ids(&mut stream).await.is_empty());
}

/// Asked to resume, a flagged stream whose cursor left the replay window
/// replays what is retained instead of being refused.
#[tokio::test(start_paused = true)]
async fn a_requested_resume_from_an_expired_cursor_replays_what_is_retained() {
    let (harness, reader) = flagged();
    let t0 = now_ms();
    let retained = minted(t0 - 1_000);
    harness.log.push(at(t0 - 1_000), record(retained));
    *harness.log.floor.lock().unwrap() = at(t0 - 2_000);

    let mut stream = resume(&harness, &reader, "1-0").await;

    assert_eq!(ids(&mut stream).await, vec![format!("{}-0", t0 - 1_000)]);
}

/// A resuming stream that falls behind ends as lagged, so its client
/// reconnects and replays what it missed; it does not skip.
#[tokio::test(start_paused = true)]
async fn a_lagging_resumed_stream_ends_so_its_client_replays() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let mut stream = resume(&harness, &reader, &uuid_at(t0).to_string()).await;

    for offset in 0..(STREAM_BUFFER + 64) as u64 {
        harness
            .publish_at(
                at(t0 + 1 + offset),
                record(minted(t0 + 1 + offset)),
                tracing::Span::none(),
            )
            .await;
    }

    let received = ids(&mut stream).await;
    assert_eq!(received.last().map(String::as_str), Some("control:lagged"));
    assert!(
        received.len() < STREAM_BUFFER + 64,
        "it ended rather than skipping"
    );
}

/// An agent reconnecting with an id minted half an hour ago replays only
/// the last two minutes, and the replay never reads the log from further
/// back: a deploy that reconnects every agent pages no more than that.
#[tokio::test(start_paused = true)]
async fn an_old_id_replays_only_the_requested_window() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let window = u64::try_from(REQUESTED_REPLAY_WINDOW.as_millis()).unwrap();
    let mut in_window = Vec::new();
    for minutes_ago in (1..=60).rev() {
        // Half a minute off the window's edge, so timing never decides.
        let ms = t0 - minutes_ago * 60_000 + 30_000;
        let event = minted(ms);
        if ms >= t0 - window {
            in_window.push(event.event_id.clone());
        }
        harness.log.push(at(ms), record(event));
    }
    let recent = minted(t0 - 10_000);
    harness.log.push(at(t0 - 10_000), record(recent.clone()));
    in_window.push(recent.event_id);

    let mut stream = resume(&harness, &reader, &uuid_at(t0 - 30 * 60_000).to_string()).await;

    assert_eq!(ids(&mut stream).await, in_window);
    let reads = harness.log.reads.lock().unwrap().clone();
    assert!(!reads.is_empty());
    assert!(
        reads.iter().all(|after| after.ms + 1 >= t0 - window),
        "{reads:?} reads before the window starting at {}",
        t0 - window
    );
}

/// A flagged stream asked to resume from an old cursor replays the same
/// window, never the whole retained log.
#[tokio::test(start_paused = true)]
async fn an_old_requested_cursor_replays_only_the_requested_window() {
    let (harness, reader) = flagged();
    let t0 = now_ms();
    let window = u64::try_from(REQUESTED_REPLAY_WINDOW.as_millis()).unwrap();
    harness
        .log
        .push(at(t0 - 30 * 60_000), record(minted(t0 - 30 * 60_000)));
    harness
        .log
        .push(at(t0 - 10_000), record(minted(t0 - 10_000)));

    let mut stream = resume(&harness, &reader, &format!("{}-0", t0 - 40 * 60_000)).await;

    assert_eq!(ids(&mut stream).await, vec![format!("{}-0", t0 - 10_000)]);
    let reads = harness.log.reads.lock().unwrap().clone();
    assert!(
        reads.iter().all(|after| after.ms + 1 >= t0 - window),
        "{reads:?}"
    );
}
