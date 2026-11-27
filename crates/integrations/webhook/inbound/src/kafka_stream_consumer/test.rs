use super::*;
use kafka_util::progress::{PartitionProgress, STALE_AFTER};
use std::cell::Cell;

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
fn heartbeats_flow_only_while_the_consumer_is_progressing() {
    let sent = Cell::new(0);
    let send_heartbeat = || sent.set(sent.get() + 1);
    let (samples, observed) = watch::channel(None);
    let mut heartbeat = Heartbeat::new(ProgressCheck::new(observed));

    assert_eq!(heartbeat.beat(send_heartbeat), Progress::NoSample);
    assert_eq!(sent.take(), 0);

    samples.send_replace(sample(Instant::now(), 0));
    assert_eq!(heartbeat.beat(send_heartbeat), Progress::Progressing);
    assert_eq!(sent.take(), 1);

    let long_ago = Instant::now().checked_sub(STALE_AFTER).expect("uptime");
    samples.send_replace(sample(long_ago, 0));
    assert_eq!(heartbeat.beat(send_heartbeat), Progress::Stale);
    assert_eq!(sent.take(), 0);

    // The same backlog position in two samples, the check between them.
    samples.send_replace(sample(Instant::now(), 3));
    heartbeat.beat(send_heartbeat);
    samples.send_replace(sample(Instant::now(), 5));
    assert_eq!(heartbeat.beat(send_heartbeat), Progress::Stuck);
    assert_eq!(sent.take(), 0);
}
