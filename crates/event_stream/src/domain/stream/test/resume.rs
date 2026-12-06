//! `resume=true` with a `Last-Event-ID`, on any stream: replay by mint time
//! from the process' feed, never refused, and a resuming stream closes when
//! it lags.

use super::*;
use crate::domain::feed::{FEED_RETENTION, RESUME_LOOKBACK};
use crate::domain::models::NormalizedEvent;
use uuid::Uuid;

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

fn record(event: NormalizedEvent) -> StreamRecord {
    public(event, entity(EntityType::Document, DOC))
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
            StreamItem::Event { event, .. } => ids.push(event.event_id.clone()),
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
        .open(
            person(reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(last_event_id.to_owned()),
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
        harness.keep_at(ms, record(event.clone()));
    }

    let mut stream = resume(&harness, &reader, &seen.event_id).await;
    let live = minted(t0 + 1_000);
    harness.publish(record(live.clone())).await;

    assert_eq!(
        ids(&mut stream).await,
        vec![close_before.event_id, after.event_id, live.event_id]
    );
}

/// An id minted from a timestamp names no event: everything kept from a few
/// seconds before it on is replayed.
#[tokio::test(start_paused = true)]
async fn an_id_minted_from_a_timestamp_replays_what_followed_it() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let before = minted(t0 - 40_000);
    let after = minted(t0 - 20_000);
    harness.keep_at(t0 - 40_000, record(before));
    harness.keep_at(t0 - 20_000, record(after.clone()));

    let mut stream = resume(&harness, &reader, &uuid_at(t0 - 30_000).to_string()).await;

    assert_eq!(ids(&mut stream).await, vec![after.event_id]);
}

/// A process consumes partitions in its own order, so replay goes by when an
/// event was minted, not where it sits in the feed.
#[tokio::test(start_paused = true)]
async fn replay_goes_by_mint_time_not_feed_order() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let seen = minted(t0 - 10_000);
    // Consumed after the named event, but minted long before it.
    let late_old = minted(t0 - 60_000);
    // Consumed before the named event, but minted after it.
    let early_new = minted(t0 - 8_000);
    harness.keep_at(t0 - 9_500, record(early_new.clone()));
    harness.keep_at(t0 - 9_000, record(seen.clone()));
    harness.keep_at(t0 - 5_000, record(late_old));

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
    harness.keep_at(
        t0 - 2_000,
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
    harness.keep_at(t0 - 1_000, record(minted(t0 - 1_000)));

    for unreadable in ["not-an-id", "00000000-0000-4000-8000-000000000000", "1-0"] {
        let mut stream = resume(&harness, &reader, unreadable).await;
        assert!(ids(&mut stream).await.is_empty(), "{unreadable}");
    }
}

/// A resuming stream that falls behind ends as lagged, so its client
/// reconnects and replays what it missed; it does not skip.
#[tokio::test(start_paused = true)]
async fn a_lagging_resumed_stream_ends_so_its_client_replays() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let mut stream = resume(&harness, &reader, &uuid_at(t0).to_string()).await;

    for offset in 0..(STREAM_BUFFER + 64) as u64 {
        harness.publish(record(minted(t0 + 1 + offset))).await;
    }

    let received = ids(&mut stream).await;
    assert_eq!(received.last().map(String::as_str), Some("control:lagged"));
    assert!(
        received.len() < STREAM_BUFFER + 64,
        "it ended rather than skipping"
    );
}

/// An agent reconnecting with an id minted half an hour ago replays only
/// the last two minutes the feed keeps: a deploy that reconnects every agent
/// replays no more than that.
#[tokio::test(start_paused = true)]
async fn an_old_id_replays_only_the_requested_window() {
    let (harness, reader) = unflagged();
    let t0 = now_ms();
    let window = u64::try_from(FEED_RETENTION.as_millis()).unwrap();
    let mut in_window = Vec::new();
    for minutes_ago in (1..=60).rev() {
        // Half a minute off the window's edge, so timing never decides.
        let ms = t0 - minutes_ago * 60_000 + 30_000;
        let event = minted(ms);
        if ms >= t0 - window {
            in_window.push(event.event_id.clone());
        }
        harness.keep_at(ms, record(event));
    }
    let recent = minted(t0 - 10_000);
    harness.keep_at(t0 - 10_000, record(recent.clone()));
    in_window.push(recent.event_id);

    let mut stream = resume(&harness, &reader, &uuid_at(t0 - 30 * 60_000).to_string()).await;

    assert_eq!(ids(&mut stream).await, in_window);
}

/// A freshly started process fills its feed with what was published in the
/// two minutes before it started, delivering none of it live: a client that
/// reconnects to it after a deploy replays its gap once the fill is done,
/// and a live-only stream sees only what was published after it started.
#[tokio::test(start_paused = true)]
async fn a_stream_resuming_on_a_fresh_process_replays_once_its_feed_is_filled() {
    let harness = Harness::filling();
    let reader = user("reader@example.com");
    harness
        .access
        .grant(EntityType::Document, DOC, reader.as_ref());
    let t0 = now_ms();
    let seen = minted(t0 - 30_000);
    let missed = minted(t0 - 20_000);
    let mut resuming = resume(&harness, &reader, &seen.event_id).await;
    let mut live_only = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await
        .unwrap();

    harness.backfill(record(seen.clone())).await;
    // Published after the process started, read while it still fills.
    let new = minted(t0 + 1_000);
    harness.publish(record(new.clone())).await;
    harness.backfill(record(missed.clone())).await;
    harness.feed.filled();

    assert_eq!(
        ids(&mut resuming).await,
        vec![new.event_id.clone(), missed.event_id]
    );
    assert_eq!(ids(&mut live_only).await, vec![new.event_id]);
}

/// A fill that never finishes holds a resuming stream back at most
/// `FILL_WAIT`; then it replays what the feed holds.
#[tokio::test(start_paused = true)]
async fn a_resuming_stream_stops_waiting_for_a_fill_that_never_finishes() {
    let harness = Harness::filling();
    let reader = user("reader@example.com");
    harness
        .access
        .grant(EntityType::Document, DOC, reader.as_ref());
    let t0 = now_ms();
    let seen = minted(t0 - 30_000);
    let after = minted(t0 - 20_000);
    harness.backfill(record(after.clone())).await;

    let mut stream = resume(&harness, &reader, &seen.event_id).await;
    assert_eq!(stream.next_now().await.map(|_| ()), None, "still waiting");
    tokio::time::sleep(crate::domain::feed::FILL_WAIT).await;

    assert_eq!(ids(&mut stream).await, vec![after.event_id]);
}
