//! Stream lifecycle: replay, the flag, lagging, revocation, coalescing and
//! limits.

use crate::domain::models::{
    ControlEvent, PrincipalKind, PublicStreamEvent, StreamItem, StreamPrincipal, StreamRecord,
    WebhookScope,
};
use crate::domain::registry::{Delivery, STREAM_BUFFER};
use crate::domain::stream::{COALESCE_WINDOW, REVALIDATE_INTERVAL, StreamError};
use crate::domain::test_support::*;
use event_access::{EntityType, Stage};
use futures::StreamExt as _;
use std::sync::atomic::Ordering;

mod heartbeat;
mod resume;
mod trace;

fn doc_event(name: &str) -> StreamRecord {
    public(
        event(name, "document", DOC),
        entity(EntityType::Document, DOC),
    )
}

fn preview_event(name: &str) -> StreamRecord {
    StreamRecord {
        event: Some(PublicStreamEvent {
            event: event(name, "document", DOC),
            audience: entity(EntityType::Document, DOC),
            stage: Stage::Preview,
        }),
        invalidations: Vec::new(),
    }
}

/// A harness whose `reader` can read `DOC` and has the flag.
fn flagged() -> (Harness, macro_user_id::user_id::MacroUserIdStr<'static>) {
    let harness = Harness::default();
    let reader = user("reader@example.com");
    harness
        .access
        .grant(EntityType::Document, DOC, reader.as_ref());
    harness.preview.enable(&reader);
    (harness, reader)
}

async fn next_id(stream: &mut Opened) -> Option<String> {
    match stream.next_now().await? {
        StreamItem::Event { event, .. } => Some(event.event_id.clone()),
        StreamItem::Heartbeat => Some("heartbeat".to_owned()),
        StreamItem::Control(control) => Some(format!("control:{}", control.name())),
    }
}

#[tokio::test(start_paused = true)]
async fn a_resumed_stream_replays_after_its_event_id_then_continues_live_without_duplicates() {
    let (harness, reader) = flagged();
    let first = harness.publish(doc_event("document.created")).await;
    let second = harness.publish(doc_event("document.updated")).await;
    let third = harness.publish(doc_event("document.deleted")).await;

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.*"]),
            Some(first.clone()),
        )
        .await
        .unwrap();
    let live = harness.publish(doc_event("document.copied")).await;

    assert_eq!(next_id(&mut stream).await, Some(second));
    assert_eq!(next_id(&mut stream).await, Some(third));
    assert_eq!(next_id(&mut stream).await, Some(live));
    assert_eq!(next_id(&mut stream).await, None);
}

#[tokio::test(start_paused = true)]
async fn replay_resolves_access_at_replay_time() {
    let (harness, reader) = flagged();
    let start = harness.publish(doc_event("document.created")).await;
    harness.publish(doc_event("document.updated")).await;
    harness
        .access
        .revoke(EntityType::Document, DOC, reader.as_ref());

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(start.to_string()),
        )
        .await
        .unwrap();

    assert_eq!(next_id(&mut stream).await, None);
}

/// A replayed event whose access cannot be resolved closes the stream as
/// lagged at the event before it, never skipping it: the client resumes from
/// its last event id and gets the event once access answers.
#[tokio::test(start_paused = true)]
async fn replay_closes_as_lagged_when_access_cannot_be_resolved() {
    let (harness, reader) = flagged();
    let start = harness.publish(doc_event("document.created")).await;
    harness.publish(doc_event("document.updated")).await;
    harness.access.state.lock().unwrap().fail = true;

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(start.to_string()),
        )
        .await
        .unwrap();

    // The lookup is retried with a backoff before the stream gives up.
    let item = tokio::time::timeout(std::time::Duration::from_secs(1), stream.items.next())
        .await
        .ok()
        .flatten();
    match item {
        Some(StreamItem::Control(ControlEvent::Lagged { .. })) => {}
        other => panic!("expected a lagged close, got {other:?}"),
    }
}

/// A replayed event whose lookup fails permanently (a deleted call's bad
/// data, a bug) admits nobody: replay skips it and continues, rather than
/// closing at it on every resume.
#[tokio::test(start_paused = true)]
async fn replay_skips_an_event_whose_access_fails_permanently_and_continues() {
    let (harness, reader) = flagged();
    harness
        .access
        .grant(EntityType::Channel, CHANNEL, reader.as_ref());
    let start = harness.publish(doc_event("document.created")).await;
    harness
        .publish(public(
            event("message.posted", "channel", CHANNEL),
            entity(EntityType::Channel, CHANNEL),
        ))
        .await;
    let after = harness.publish(doc_event("document.updated")).await;
    harness.access.break_entity(EntityType::Channel, CHANNEL);

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["message.posted", "document.updated"]),
            Some(start.to_string()),
        )
        .await
        .unwrap();

    assert_eq!(next_id(&mut stream).await, Some(after));
    assert_eq!(next_id(&mut stream).await, None);
}

#[tokio::test(start_paused = true)]
async fn a_stream_that_falls_behind_is_closed_with_its_last_event_id() {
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
    let first = harness.publish(doc_event("document.updated")).await;
    assert_eq!(next_id(&mut stream).await, Some(first.clone()));

    // The client stops reading: the transport and the stream's buffer fill.
    for _ in 0..(STREAM_BUFFER + 64) {
        harness.publish(doc_event("document.updated")).await;
    }

    let mut last_event = first;
    let control = loop {
        match stream.next_now().await {
            Some(StreamItem::Event { event, .. }) => last_event = event.event_id.clone(),
            Some(StreamItem::Heartbeat) => {}
            Some(StreamItem::Control(control)) => break control,
            None => panic!("the stream ended without a control event"),
        }
    };
    assert_eq!(
        control,
        ControlEvent::Lagged {
            last_event_id: Some(last_event)
        }
    );
    assert_eq!(stream.next_now().await.map(|_| ()), None);
}

#[tokio::test(start_paused = true)]
async fn a_revoked_credential_closes_the_stream_at_the_next_check() {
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

    stream.valid.store(false, Ordering::SeqCst);
    tokio::time::sleep(REVALIDATE_INTERVAL).await;

    assert_eq!(
        next_id(&mut stream).await.as_deref(),
        Some("control:revoked")
    );
}

#[tokio::test(start_paused = true)]
async fn high_frequency_events_are_coalesced_per_entity_latest_wins() {
    let (harness, reader) = flagged();
    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.interaction"]),
            None,
        )
        .await
        .unwrap();

    let first = harness.publish(doc_event("document.interaction")).await;
    harness.publish(doc_event("document.interaction")).await;
    let latest = harness.publish(doc_event("document.interaction")).await;

    assert_eq!(next_id(&mut stream).await, Some(first));
    assert_eq!(next_id(&mut stream).await, None, "held for the window");
    tokio::time::sleep(COALESCE_WINDOW).await;
    assert_eq!(next_id(&mut stream).await, Some(latest));
    assert_eq!(next_id(&mut stream).await, None);
}

#[tokio::test(start_paused = true)]
async fn an_api_key_holds_at_most_five_streams() {
    let harness = Harness::default();
    let holder = user("holder@example.com");
    harness.preview.enable(&holder);
    let key = StreamPrincipal {
        kind: PrincipalKind::User {
            user: holder,
            api_key: true,
        },
        credential_id: "key-digest".to_owned(),
    };
    let mut open = Vec::new();
    for _ in 0..5 {
        open.push(
            harness
                .open(
                    key.clone(),
                    WebhookScope::User,
                    filter(&["document.updated"]),
                    None,
                )
                .await
                .unwrap(),
        );
    }

    let sixth = harness
        .open(
            key.clone(),
            WebhookScope::User,
            filter(&["document.updated"]),
            None,
        )
        .await;
    assert!(matches!(sixth, Err(StreamError::TooManyStreams)));

    // Closing one frees its lease once its task has run; with the clock
    // paused, this sleep returns only after every task is idle.
    drop(open.pop());
    tokio::time::sleep(std::time::Duration::from_millis(1)).await;
    assert!(
        harness
            .open(key, WebhookScope::User, filter(&["document.updated"]), None)
            .await
            .is_ok()
    );
}

#[tokio::test(start_paused = true)]
async fn without_the_flag_a_stream_behaves_as_before() {
    let harness = Harness::default();
    let reader = user("reader@example.com");
    harness
        .access
        .grant(EntityType::Document, DOC, reader.as_ref());
    harness.publish(doc_event("document.updated")).await;

    // `document.*` is a literal name, and preview events never arrive.
    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.*", "document.updated", "document.content_changed"]),
            None,
        )
        .await
        .unwrap();
    harness.publish(doc_event("document.deleted")).await;
    harness
        .publish(preview_event("document.content_changed"))
        .await;
    let stable = event("document.updated", "document", DOC);
    let event_id = stable.event_id.clone();
    harness
        .publish(public(stable, entity(EntityType::Document, DOC)))
        .await;

    assert_eq!(
        next_id(&mut stream).await,
        Some(event_id),
        "SSE ids are broker event ids"
    );
    assert_eq!(next_id(&mut stream).await, None);
}

#[tokio::test(start_paused = true)]
async fn with_the_flag_preview_events_and_wildcards_arrive() {
    let (harness, reader) = flagged();
    let mut stream = harness
        .open(person(&reader), WebhookScope::User, filter(&["*"]), None)
        .await
        .unwrap();

    harness.publish(preview_event("document.updated")).await;

    assert!(next_id(&mut stream).await.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_flagged_callers_malformed_wildcard_is_refused() {
    let harness = Harness::default();
    let reader = user("reader@example.com");
    harness.preview.enable(&reader);

    let opened = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["doc*ument"]),
            None,
        )
        .await;

    assert!(matches!(opened, Err(StreamError::BadRequest(_))));
}

/// Without the flag any `*` string is a literal name, as before wildcards.
#[tokio::test(start_paused = true)]
async fn an_unflagged_callers_odd_star_string_is_a_literal() {
    let harness = Harness::default();
    let reader = user("reader@example.com");

    let opened = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["doc*ument"]),
            None,
        )
        .await;

    assert!(opened.is_ok());
}

#[tokio::test(start_paused = true)]
async fn team_scope_needs_a_team() {
    let harness = Harness::default();
    let loner = user("loner@example.com");

    let opened = harness
        .open(
            person(&loner),
            WebhookScope::Team,
            filter(&["webhook.created"]),
            None,
        )
        .await;

    assert!(matches!(opened, Err(StreamError::BadRequest(_))));
}

/// The fan-out can hand a resuming stream an event its replay already
/// considered (kept before the replay read the feed, delivered after): it is
/// not sent twice.
#[tokio::test(start_paused = true)]
async fn a_live_delivery_the_replay_considered_is_not_sent_twice() {
    let (harness, reader) = flagged();
    let seen = harness.publish(doc_event("document.created")).await;
    // Kept, but not yet fanned out when the stream opens.
    let pending = doc_event("document.updated");
    let entry = harness
        .feed
        .keep(pending.event.clone().unwrap(), None, None, now_ms());

    let mut stream = harness
        .open(
            person(&reader),
            WebhookScope::User,
            filter(&["document.updated"]),
            Some(seen),
        )
        .await
        .unwrap();
    assert_eq!(
        next_id(&mut stream).await.as_deref(),
        Some(entry.event.event_id.as_str())
    );
    for matched in harness.registry.matching(&entry.event, entry.stage) {
        harness.registry.deliver(
            matched.id,
            Delivery {
                seq: entry.seq,
                event: entry.event.clone(),
                trace: None,
            },
        );
    }

    assert_eq!(next_id(&mut stream).await, None);
}

fn now_ms() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap()
}

/// Unflagged streams keep the original contract: no concurrency limit, a 50
/// filter cap, no credential re-check, and a full buffer skips events
/// instead of closing the stream.
mod unflagged {
    use super::*;

    fn reader_with_access() -> (Harness, macro_user_id::user_id::MacroUserIdStr<'static>) {
        let harness = Harness::default();
        let reader = user("reader@example.com");
        harness
            .access
            .grant(EntityType::Document, DOC, reader.as_ref());
        (harness, reader)
    }

    #[tokio::test(start_paused = true)]
    async fn an_api_key_opens_more_than_five_streams() {
        let (harness, reader) = reader_with_access();
        let key = StreamPrincipal {
            kind: PrincipalKind::User {
                user: reader,
                api_key: true,
            },
            credential_id: "key-digest".to_owned(),
        };
        let mut open = Vec::new();
        for _ in 0..6 {
            open.push(
                harness
                    .open(
                        key.clone(),
                        WebhookScope::User,
                        filter(&["document.updated"]),
                        None,
                    )
                    .await
                    .unwrap(),
            );
        }
        assert_eq!(open.len(), 6);
    }

    #[tokio::test(start_paused = true)]
    async fn fifty_filters_are_accepted_and_the_flag_caps_at_32() {
        let (harness, reader) = reader_with_access();
        let fifty: Vec<_> = (0..50)
            .flat_map(|_| filter(&["document.updated"]))
            .collect();
        let thirty_three: Vec<_> = (0..33)
            .flat_map(|_| filter(&["document.updated"]))
            .collect();

        assert!(
            harness
                .open(person(&reader), WebhookScope::User, fifty, None)
                .await
                .is_ok()
        );
        harness.preview.enable(&reader);
        assert!(matches!(
            harness
                .open(person(&reader), WebhookScope::User, thirty_three, None)
                .await,
            Err(StreamError::BadRequest(_))
        ));
    }

    #[tokio::test(start_paused = true)]
    async fn an_expired_credential_does_not_close_the_stream() {
        let (harness, reader) = reader_with_access();
        let mut stream = harness
            .open(
                person(&reader),
                WebhookScope::User,
                filter(&["document.updated"]),
                None,
            )
            .await
            .unwrap();

        stream.valid.store(false, Ordering::SeqCst);
        tokio::time::sleep(REVALIDATE_INTERVAL * 2).await;
        harness.publish(doc_event("document.updated")).await;

        assert_eq!(
            stream.next_event_name().await.as_deref(),
            Some("document.updated")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_stream_that_falls_behind_skips_events_and_carries_on() {
        let (harness, reader) = reader_with_access();
        let mut stream = harness
            .open(
                person(&reader),
                WebhookScope::User,
                filter(&["document.updated"]),
                None,
            )
            .await
            .unwrap();
        for _ in 0..(STREAM_BUFFER + 64) {
            harness.publish(doc_event("document.updated")).await;
        }

        let mut received = 0;
        while let Some(item) = stream.next_now().await {
            match item {
                StreamItem::Event { .. } => received += 1,
                StreamItem::Heartbeat => {}
                StreamItem::Control(control) => panic!("unexpected control event {control:?}"),
            }
        }
        assert!(received < STREAM_BUFFER + 64, "some events were skipped");

        harness.publish(doc_event("document.updated")).await;
        assert_eq!(
            stream.next_event_name().await.as_deref(),
            Some("document.updated")
        );
    }
}
