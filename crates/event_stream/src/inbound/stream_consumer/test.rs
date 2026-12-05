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

fn catch_up(topic: &str, partition: i32, start: i64, end: i64) -> CatchUp {
    CatchUp {
        topic: topic.to_owned(),
        partition,
        start,
        end,
    }
}

#[test]
fn records_before_each_partitions_end_offset_fill_and_later_ones_are_live() {
    let mut fill = Fill::new(vec![
        catch_up("macro.document", 0, 10, 12),
        catch_up("macro.channel", 1, 3, 4),
    ]);
    assert!(!fill.is_done());

    assert!(fill.consumed("macro.document", 0, 10));
    // A partition that had nothing to fill is live from its first record.
    assert!(!fill.consumed("macro.document", 1, 0));
    assert!(fill.consumed("macro.channel", 1, 3), "its last filling record");
    assert!(!fill.consumed("macro.channel", 1, 4));
    assert!(!fill.is_done());

    assert!(fill.consumed("macro.document", 0, 11));
    assert!(fill.is_done());
    assert!(!fill.consumed("macro.document", 0, 12));
}

#[test]
fn a_consumer_with_nothing_to_fill_is_done_and_never_overdue() {
    let fill = Fill::default();

    assert!(fill.is_done());
    assert!(!fill.overdue());
}

#[test]
fn a_fill_still_pending_after_the_wait_is_overdue() {
    let mut fill = Fill::new(vec![catch_up("macro.document", 0, 0, 5)]);
    assert!(!fill.overdue());

    fill.started = Instant::now().checked_sub(FILL_WAIT).expect("uptime");
    assert!(fill.overdue());
}
