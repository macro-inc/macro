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
    let mut heartbeat = WriterHeartbeat::new(ProgressCheck::new(observed));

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
