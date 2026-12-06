use super::*;
use crate::domain::test_support::{DOC, entity, event};
use event_access::EntityType;

const T0: u64 = 1_800_000_000_000;

fn uuid_at(ms: u64) -> Uuid {
    Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        ms / 1_000,
        u32::try_from(ms % 1_000).unwrap() * 1_000_000,
    ))
}

/// A public document event minted at `ms`.
fn minted(ms: u64) -> PublicStreamEvent {
    PublicStreamEvent {
        event: NormalizedEvent {
            event_id: uuid_at(ms).to_string(),
            ..event("document.updated", "document", DOC)
        },
        audience: entity(EntityType::Document, DOC),
        stage: Stage::Stable,
    }
}

fn ids(replay: &Replay) -> Vec<String> {
    replay
        .entries
        .iter()
        .map(|entry| entry.event.event_id.clone())
        .collect()
}

#[test]
fn sequence_numbers_follow_consumption_and_the_replay_says_where_it_stopped() {
    let feed = StreamFeed::default();
    let first = feed.keep(minted(T0), None, None, T0);
    let second = feed.keep(minted(T0 + 1), None, None, T0 + 1);

    assert_eq!((first.seq, second.seq), (1, 2));
    let replay = feed.since(0, "", T0 + 2);
    assert_eq!(replay.through, 2);
    assert_eq!(
        ids(&replay),
        vec![first.event.event_id.clone(), second.event.event_id.clone()]
    );
}

#[test]
fn the_named_event_is_never_replayed_and_older_mints_are_left_out() {
    let feed = StreamFeed::default();
    let old = feed.keep(minted(T0 - 10_000), None, None, T0);
    let named = feed.keep(minted(T0), None, None, T0);
    let after = feed.keep(minted(T0 + 1_000), None, None, T0 + 1_000);

    let replay = feed.since(T0 - 5_000, &named.event.event_id, T0 + 2_000);

    assert_eq!(ids(&replay), vec![after.event.event_id.clone()]);
    assert!(!ids(&replay).contains(&old.event.event_id));
}

#[test]
fn an_event_older_than_the_retention_is_dropped_on_keep_and_never_replayed() {
    let feed = StreamFeed::new(10, Duration::from_secs(120));
    feed.keep(minted(T0), None, None, T0);

    // Not pruned yet (nothing kept since), but past the retention on read.
    assert!(feed.since(0, "", T0 + 120_001).entries.is_empty());

    let fresh = feed.keep(minted(T0 + 120_001), None, None, T0 + 120_001);
    assert_eq!(
        ids(&feed.since(0, "", T0 + 120_001)),
        vec![fresh.event.event_id.clone()]
    );
}

#[test]
fn the_feed_keeps_at_most_its_capacity() {
    let feed = StreamFeed::new(2, Duration::from_secs(120));
    feed.keep(minted(T0), None, None, T0);
    let second = feed.keep(minted(T0 + 1), None, None, T0 + 1);
    let third = feed.keep(minted(T0 + 2), None, None, T0 + 2);

    let replay = feed.since(0, "", T0 + 3);

    assert_eq!(
        ids(&replay),
        vec![second.event.event_id.clone(), third.event.event_id.clone()]
    );
    assert_eq!(replay.through, 3);
}

/// An outbox can publish an event long after it minted its id: a client
/// whose last event was published before it has not seen it.
#[test]
fn an_event_published_after_its_mint_is_replayed_by_when_it_was_published() {
    let feed = StreamFeed::default();
    let named = feed.keep(minted(T0), None, Some(T0), T0);
    let late = feed.keep(minted(T0 - 30_000), None, Some(T0 + 1_000), T0 + 1_000);
    let old = feed.keep(minted(T0 - 30_000), None, Some(T0 - 29_000), T0 + 1_000);

    let replay = feed.since(T0 - 5_000, &named.event.event_id, T0 + 2_000);

    assert_eq!(ids(&replay), vec![late.event.event_id.clone()]);
    assert!(!ids(&replay).contains(&old.event.event_id));
}

/// An id that is not a UUIDv7 goes by when it was consumed.
#[test]
fn an_event_without_a_v7_id_goes_by_its_consumption_time() {
    let feed = StreamFeed::default();
    let mut legacy = minted(T0);
    legacy.event.event_id = "not-a-uuid".to_owned();
    feed.keep(legacy, None, None, T0 + 10_000);

    assert_eq!(feed.since(T0 + 5_000, "", T0 + 10_000).entries.len(), 1);
    assert!(feed.since(T0 + 20_000, "", T0 + 20_000).entries.is_empty());
}

#[test]
fn only_uuid_v7_ids_have_a_mint_time() {
    assert_eq!(uuid_v7_ms(uuid_at(T0)), Some(T0));
    assert_eq!(uuid_v7_ms(Uuid::nil()), None);
}

#[tokio::test(start_paused = true)]
async fn a_feed_with_nothing_to_fill_is_filled() {
    assert!(StreamFeed::default().wait_filled(Duration::ZERO).await);
}

#[tokio::test(start_paused = true)]
async fn an_unfilled_feed_is_waited_for_until_filled_or_timeout() {
    let feed = Arc::new(StreamFeed::unfilled(10, FEED_RETENTION));

    assert!(
        !feed.wait_filled(FILL_WAIT).await,
        "gives up after the wait"
    );

    let waiting = tokio::spawn({
        let feed = feed.clone();
        async move { feed.wait_filled(FILL_WAIT).await }
    });
    tokio::task::yield_now().await;
    feed.filled();
    assert!(waiting.await.expect("waiter"));
}

#[test]
fn over_capacity_within_the_retention_evicts_the_oldest_early() {
    let feed = StreamFeed::new(2, FEED_RETENTION);
    feed.keep(minted(T0), None, None, T0);
    let second = feed.keep(minted(T0 + 1), None, None, T0 + 1);
    let third = feed.keep(minted(T0 + 2), None, None, T0 + 2);

    assert_eq!(
        ids(&feed.since(0, "", T0 + 3)),
        vec![second.event.event_id.clone(), third.event.event_id.clone()]
    );
    assert_eq!(feed.evicted_early(), 1);
}

#[test]
fn eviction_past_the_retention_is_not_early() {
    let feed = StreamFeed::new(2, FEED_RETENTION);
    feed.keep(minted(T0), None, None, T0);
    feed.keep(minted(T0 + 1), None, None, T0 + 1);
    let fresh = feed.keep(minted(T0 + 120_002), None, None, T0 + 120_002);

    assert_eq!(
        ids(&feed.since(0, "", T0 + 120_002)),
        vec![fresh.event.event_id.clone()]
    );
    assert_eq!(feed.evicted_early(), 0);
}
