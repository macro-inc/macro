use super::*;
use kafka_util::progress::{PartitionProgress, STALE_AFTER};

fn sample(received_at: Instant, pending: u64) -> Option<Arc<ProgressSample>> {
    Some(Arc::new(ProgressSample {
        received_at,
        sampled_at: chrono::Utc::now().timestamp(),
        partitions: vec![PartitionProgress {
            topic: "macro.agent_sessions".to_owned(),
            partition: 0,
            broker_up: true,
            position: Some(7),
            pending: Some(pending),
            prefetched: Some(0),
        }],
    }))
}

#[test]
fn heartbeats_are_due_only_while_the_consumer_is_progressing() {
    let (samples, observed) = watch::channel(None);
    let mut heartbeat = Heartbeat::new(ProgressCheck::new(observed));

    assert_eq!(heartbeat.beat(), Progress::NoSample);

    samples.send_replace(sample(Instant::now(), 0));
    assert_eq!(heartbeat.beat(), Progress::Progressing);

    let long_ago = Instant::now().checked_sub(STALE_AFTER).expect("uptime");
    samples.send_replace(sample(long_ago, 0));
    assert_eq!(heartbeat.beat(), Progress::Stale);

    // The same backlog position in two samples, the check between them.
    samples.send_replace(sample(Instant::now(), 3));
    heartbeat.beat();
    samples.send_replace(sample(Instant::now(), 5));
    assert_eq!(heartbeat.beat(), Progress::Stuck);
}

fn range(topic: &str, partition: i32, start: i64, end: i64) -> PartitionRange {
    PartitionRange {
        topic: topic.to_owned(),
        partition,
        start,
        end,
    }
}

#[test]
fn records_before_each_partitions_end_offset_fill_and_later_ones_are_live() {
    let feed = StreamFeed::unfilled(10, FEED_RETENTION);
    let mut fill = Fill::new(&[
        range("macro.document", 0, 10, 12),
        // Nothing published there since the fill's start.
        range("macro.document", 1, 4, 4),
        range("macro.channel", 1, 3, 4),
    ]);
    assert!(!fill.settle(&feed));

    assert!(fill.consumed("macro.document", 0, 10));
    assert!(!fill.consumed("macro.document", 1, 4));
    assert!(
        fill.consumed("macro.channel", 1, 3),
        "its last filling record"
    );
    assert!(!fill.consumed("macro.channel", 1, 4));
    assert!(!fill.settle(&feed));

    assert!(fill.consumed("macro.document", 0, 11));
    assert!(fill.settle(&feed));
    assert!(!fill.consumed("macro.document", 0, 12));
}

#[tokio::test]
async fn a_consumer_with_nothing_to_fill_marks_the_feed_filled_at_once() {
    let feed = StreamFeed::unfilled(10, FEED_RETENTION);

    assert!(Fill::default().settle(&feed));
    assert!(feed.wait_filled(Duration::ZERO).await);
}

/// Resuming streams stop waiting, but what is still to fill stays out of
/// live delivery: a stream that never asked to resume never gets an event
/// published before the process started.
#[tokio::test]
async fn a_fill_given_up_still_keeps_its_records_out_of_live_delivery() {
    let feed = StreamFeed::unfilled(10, FEED_RETENTION);
    let mut fill = Fill::new(&[range("macro.document", 0, 0, 5)]);
    assert!(!fill.settle(&feed));

    fill.started = Instant::now().checked_sub(FILL_WAIT).expect("uptime");
    assert!(fill.settle(&feed));
    assert!(feed.wait_filled(Duration::ZERO).await);
    assert!(fill.consumed("macro.document", 0, 1));
}

#[test]
fn positions_follow_each_partition_and_a_restart_reads_them() {
    let mut state = StreamConsumerState::default();
    advance(&mut state.positions, "macro.document", 0, 7);
    advance(&mut state.positions, "macro.document", 1, 3);
    advance(&mut state.positions, "macro.document", 0, 8);

    assert_eq!(state.position("macro.document", 0), Some(8));
    assert_eq!(state.position("macro.document", 1), Some(3));
    assert_eq!(state.position("macro.channel", 0), None);
}

#[test]
fn a_topic_switched_off_forgets_its_position_so_switching_it_on_starts_at_its_head() {
    let mut state = StreamConsumerState::default();
    advance(&mut state.positions, "macro.documents", 0, 7);
    advance(&mut state.positions, "macro.email", 0, 40);

    state.forget_unassigned(&["macro.documents"]);

    assert_eq!(state.position("macro.documents", 0), Some(7));
    // Assigned again, it has no position, so it starts at its end offset.
    assert_eq!(state.position("macro.email", 0), None);
}
