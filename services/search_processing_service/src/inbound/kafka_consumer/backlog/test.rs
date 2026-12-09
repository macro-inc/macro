use super::*;
use crate::inbound::kafka_consumer::offsets::RecordPosition;

const TOPIC: &str = "macro.email";
const T0: i64 = 1_700_000_000_000;
const SECOND: i64 = 1_000;

fn reading(partition: i32, position: Option<i64>, high_watermark: Option<i64>) -> PartitionReading {
    PartitionReading {
        topic: TOPIC,
        partition,
        position,
        high_watermark,
    }
}

fn at(partition: i32, offset: i64) -> RecordPosition {
    RecordPosition {
        topic: TOPIC,
        partition,
        offset,
    }
}

/// Samples `readings` at `now_ms` and returns each partition's age.
fn sample(
    sampler: &mut BacklogSampler,
    now_ms: i64,
    readings: &[PartitionReading],
    ledger: &OffsetLedger,
) -> Vec<(i32, u64)> {
    sampler.sample(now_ms, Instant::now(), readings, ledger);
    sampler
        .ages
        .fresh(Instant::now())
        .into_iter()
        .map(|(_, partition, age_ms)| (partition, age_ms))
        .collect()
}

#[test]
fn a_caught_up_partition_reads_zero() {
    let ages = PendingAges::default();
    let mut sampler = BacklogSampler::new(ages);

    let readings = [reading(0, Some(40), Some(40))];
    assert_eq!(
        sample(&mut sampler, T0, &readings, &OffsetLedger::default()),
        [(0, 0)]
    );
}

#[test]
fn an_unfinished_record_ages_from_its_broker_timestamp_while_the_consumer_is_stalled() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 5), Some(T0 - 42 * SECOND));
    ledger.received(at(0, 6), Some(T0 - 41 * SECOND));
    let readings = [reading(0, Some(7), Some(9))];

    assert_eq!(sample(&mut sampler, T0, &readings, &ledger), [(0, 42_000)]);
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &readings, &ledger),
        [(0, 52_000)],
        "nothing moves, so the age keeps rising"
    );

    ledger.started(at(0, 5));
    ledger.finished(at(0, 5));
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &readings, &ledger),
        [(0, 61_000)]
    );
}

#[test]
fn a_record_not_yet_received_ages_from_the_first_sample_that_saw_it() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();

    assert_eq!(
        sample(&mut sampler, T0, &[reading(0, Some(10), Some(10))], &ledger),
        [(0, 0)]
    );
    // Offsets 10 and 11 arrive and wait in the prefetch queue behind other
    // partitions' records.
    let behind = [reading(0, Some(10), Some(12))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &behind, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &behind, &ledger),
        [(0, 10_000)]
    );
    // 10 was received and finished, so 11 is next; 12 to 14 arrive.
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 30 * SECOND,
            &[reading(0, Some(11), Some(15))],
            &ledger
        ),
        [(0, 20_000)]
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 40 * SECOND,
            &[reading(0, Some(12), Some(15))],
            &ledger
        ),
        [(0, 10_000)],
        "the watermark first passed 12 at the T0 + 30 s sample"
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 50 * SECOND,
            &[reading(0, Some(15), Some(15))],
            &ledger
        ),
        [(0, 0)]
    );
}

#[test]
fn before_its_first_record_a_partition_counts_from_its_first_sample() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();

    assert_eq!(
        sample(&mut sampler, T0, &[reading(0, None, Some(100))], &ledger),
        [(0, 0)]
    );
    let arrived = [reading(0, None, Some(103))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &arrived, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 30 * SECOND, &arrived, &ledger),
        [(0, 20_000)]
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 40 * SECOND,
            &[reading(0, None, None)],
            &ledger
        ),
        [(0, 30_000)],
        "a partition without a fetched watermark keeps what it saw"
    );
}

#[test]
fn a_partition_with_nothing_known_reads_zero() {
    let mut sampler = BacklogSampler::new(PendingAges::default());

    assert_eq!(
        sample(
            &mut sampler,
            T0,
            &[reading(0, None, None)],
            &OffsetLedger::default()
        ),
        [(0, 0)]
    );
}

#[test]
fn revoked_partitions_and_a_dropped_sampler_stop_reporting() {
    let ages = PendingAges::default();
    let mut sampler = BacklogSampler::new(ages.clone());
    let ledger = OffsetLedger::default();

    assert_eq!(
        sample(
            &mut sampler,
            T0,
            &[reading(0, Some(1), Some(1)), reading(1, Some(1), Some(1))],
            &ledger
        ),
        [(0, 0), (1, 0)]
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 10 * SECOND,
            &[reading(1, Some(1), Some(1))],
            &ledger
        ),
        [(1, 0)]
    );

    drop(sampler);
    assert!(ages.fresh(Instant::now()).is_empty());
}

#[test]
fn a_long_stall_keeps_its_history_bounded_and_never_reads_younger_than_it_is() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    let samples = 3 * HISTORY_LIMIT as i64;

    // The position stays at 0 while one record arrives per sample.
    for sample_index in 0..samples {
        sampler.sample(
            T0 + sample_index * 10 * SECOND,
            Instant::now(),
            &[reading(0, Some(0), Some(sample_index + 1))],
            &ledger,
        );
    }
    let history = &sampler.partitions[&(TOPIC, 0)];
    assert!(history.seen.len() <= HISTORY_LIMIT);
    let now = T0 + samples * 10 * SECOND;

    // Record `offset` arrived at the sample with index `offset`.
    for offset in [0, 1, 500, samples - 1] {
        let age = sample(
            &mut sampler,
            now,
            &[reading(0, Some(offset), Some(samples))],
            &ledger,
        );
        let truth = u64::try_from(now - (T0 + offset * 10 * SECOND)).expect("positive age");
        assert!(age[0].1 >= truth, "offset {offset}: {} < {truth}", age[0].1);
        assert!(
            age[0].1 - truth <= 80 * 10 * 1_000,
            "offset {offset}: off by more than the thinned gap"
        );
    }
}

#[test]
fn a_backlog_inherited_at_assignment_ages_from_the_newest_received_record() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let mut ledger = OffsetLedger::default();
    let hour = 3_600 * SECOND;
    // Restarted 3 h behind: offsets 9 and below were received and finished,
    // and the first sample already sees the watermark at 1000.
    ledger.received(at(0, 9), Some(T0 - 3 * hour));
    ledger.started(at(0, 9));
    ledger.finished(at(0, 9));

    assert_eq!(
        sample(
            &mut sampler,
            T0,
            &[reading(0, Some(10), Some(1_000))],
            &ledger
        ),
        [(0, 3 * 3_600_000)],
        "the inherited backlog is not caught up at the first sample"
    );

    ledger.received(at(0, 499), Some(T0 - 2 * hour));
    ledger.started(at(0, 499));
    ledger.finished(at(0, 499));
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 10 * SECOND,
            &[reading(0, Some(500), Some(1_000))],
            &ledger
        ),
        [(0, 2 * 3_600_000 + 10_000)]
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 20 * SECOND,
            &[reading(0, Some(1_000), Some(1_000))],
            &ledger
        ),
        [(0, 0)]
    );
}

#[test]
fn a_partition_reassigned_between_samples_starts_over() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();

    assert_eq!(
        sample(&mut sampler, T0, &[reading(0, Some(50), Some(50))], &ledger),
        [(0, 0)]
    );
    // Another member processed 50 to 79, then the partition came back.
    let reassigned = [reading(0, None, Some(80))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &reassigned, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &reassigned, &ledger),
        [(0, 0)],
        "records seen before the reassignment are not pending"
    );
}

#[test]
fn a_reading_ignores_unset_positions_and_unfetched_watermarks() {
    assert_eq!(
        PartitionReading::new(TOPIC, 2, Offset::Offset(7), Some((0, 12))),
        reading(2, Some(7), Some(12))
    );
    assert_eq!(
        PartitionReading::new(TOPIC, 2, Offset::Invalid, Some((-1_001, -1_001))),
        reading(2, None, None)
    );
    assert_eq!(
        PartitionReading::new(TOPIC, 2, Offset::Invalid, None),
        reading(2, None, None)
    );
}

#[test]
fn an_open_record_past_the_position_does_not_hide_an_older_unreceived_one() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let mut ledger = OffsetLedger::default();
    // A worker still holds 100 from before the partition was revoked; it came
    // back committed at 51, and 51 has not been received again.
    ledger.received(at(0, 100), Some(T0 - 5 * SECOND));
    ledger.started(at(0, 100));
    ledger.received(at(0, 50), Some(T0 - 60 * SECOND));
    ledger.started(at(0, 50));
    ledger.finished(at(0, 50));

    assert_eq!(
        sample(
            &mut sampler,
            T0,
            &[reading(0, Some(51), Some(120))],
            &ledger
        ),
        [(0, 60_000)],
        "51 counts from the newest received record, not from 100"
    );
}

fn observe_fetch(
    sampler: &BacklogSampler,
    now_ms: i64,
    rebalance_count: i64,
    next_offset: i64,
    high: i64,
    queued: i64,
) {
    use rdkafka::statistics::{Broker, ConsumerGroup, Partition, Statistics, Topic};

    let statistics = Statistics {
        time: now_ms / SECOND,
        cgrp: Some(ConsumerGroup {
            rebalance_cnt: rebalance_count,
            ..Default::default()
        }),
        brokers: HashMap::from([(
            "mock".to_owned(),
            Broker {
                nodeid: 1,
                state: "UP".to_owned(),
                ..Default::default()
            },
        )]),
        topics: HashMap::from([(
            TOPIC.to_owned(),
            Topic {
                partitions: HashMap::from([(
                    0,
                    Partition {
                        partition: 0,
                        broker: 1,
                        desired: true,
                        fetch_state: "active".to_owned(),
                        app_offset: -1001,
                        next_offset,
                        hi_offset: high,
                        fetchq_cnt: queued,
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            },
        )]),
        ..Default::default()
    };
    sampler.statistics_observer()(&statistics);
}

#[test]
fn the_first_statistics_count_preserves_the_age_of_new_work() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 1), Some(T0 - 3_600 * SECOND));
    ledger.started(at(0, 1));
    ledger.finished(at(0, 1));
    assert_eq!(
        sample(&mut sampler, T0, &[reading(0, Some(2), Some(2))], &ledger),
        [(0, 0)]
    );

    observe_fetch(&sampler, T0 + 10 * SECOND, 1, 3, 3, 1);
    let queued = [reading(0, Some(2), Some(3))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &queued, &ledger),
        [(0, 0)],
        "new work must not inherit the completed record's hour-old timestamp"
    );
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &queued, &ledger),
        [(0, 10_000)]
    );
}

#[test]
fn reassignment_at_the_committed_end_does_not_age_a_cached_watermark_change() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    sample(&mut sampler, T0, &[reading(0, Some(1), Some(1))], &ledger);
    observe_fetch(&sampler, T0 + 10 * SECOND, 2, 1, 1, 0);
    sample(
        &mut sampler,
        T0 + 10 * SECOND,
        &[reading(0, None, Some(1))],
        &ledger,
    );

    // Another consumer processed offset 1. On reassignment the cached high
    // goes from 1 to 2, but app_offset stays unset until the next delivery.
    observe_fetch(&sampler, T0 + 20 * SECOND, 2, 2, 2, 0);
    let reassigned = [reading(0, None, Some(2))];
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &reassigned, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 80 * SECOND, &reassigned, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 8_380 * SECOND, &reassigned, &ledger),
        [(0, 0)]
    );
}

#[test]
fn prefetched_records_age_before_first_delivery_even_when_statistics_stop() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    sample(&mut sampler, T0, &[reading(0, None, Some(1))], &ledger);

    observe_fetch(&sampler, T0 + 10 * SECOND, 1, 2, 2, 1);
    let queued = [reading(0, None, Some(2))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND + 1, &queued, &ledger),
        [(0, 1)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &queued, &ledger),
        [(0, 10_000)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 80 * SECOND, &queued, &ledger),
        [(0, 70_000)]
    );
}

#[test]
fn a_new_watermark_does_not_restart_the_age_of_prefetched_work() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    observe_fetch(&sampler, T0, 1, 2, 2, 1);
    sample(&mut sampler, T0 + 1, &[reading(0, None, Some(2))], &ledger);

    assert_eq!(
        sample(
            &mut sampler,
            T0 + 20 * SECOND,
            &[reading(0, None, Some(3))],
            &ledger
        ),
        [(0, 20_000)]
    );
    assert_eq!(
        sample(
            &mut sampler,
            T0 + 80 * SECOND,
            &[reading(0, None, Some(3))],
            &ledger
        ),
        [(0, 80_000)]
    );
}

#[test]
fn delayed_statistics_do_not_clear_newly_pending_work() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    sample(&mut sampler, T0, &[reading(0, Some(1), Some(1))], &ledger);
    sample(
        &mut sampler,
        T0 + 60 * SECOND,
        &[reading(0, None, Some(1))],
        &ledger,
    );
    let queued = [reading(0, None, Some(2))];
    sample(&mut sampler, T0 + 70 * SECOND, &queued, &ledger);

    // Delivered now, but produced by librdkafka before the reassignment.
    observe_fetch(&sampler, T0, 1, 2, 2, 0);
    assert_eq!(
        sample(&mut sampler, T0 + 80 * SECOND, &queued, &ledger),
        [(0, 10_000)]
    );
}

#[test]
fn statistics_from_before_the_position_reset_cannot_confirm_the_new_assignment() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    observe_fetch(&sampler, T0, 1, 2, 2, 0);
    sample(&mut sampler, T0, &[reading(0, Some(1), Some(1))], &ledger);
    sample(
        &mut sampler,
        T0 + 10 * SECOND,
        &[reading(0, None, Some(1))],
        &ledger,
    );
    let queued = [reading(0, None, Some(2))];
    sample(&mut sampler, T0 + 15 * SECOND, &queued, &ledger);

    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &queued, &ledger),
        [(0, 5_000)]
    );
}

#[test]
fn a_delayed_rebalance_count_cannot_erase_a_newer_position_reset() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    observe_fetch(&sampler, T0, 0, 1, 1, 0);
    sample(&mut sampler, T0, &[reading(0, Some(1), Some(1))], &ledger);
    sample(
        &mut sampler,
        T0 + 10 * SECOND,
        &[reading(0, None, Some(1))],
        &ledger,
    );
    let queued = [reading(0, None, Some(2))];
    sample(&mut sampler, T0 + 15 * SECOND, &queued, &ledger);

    observe_fetch(&sampler, T0 + 5 * SECOND, 1, 2, 2, 0);
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &queued, &ledger),
        [(0, 5_000)]
    );
}

#[test]
fn caught_up_fetches_do_not_hide_an_old_workers_unfinished_record() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 0), Some(T0 - 40 * SECOND));
    ledger.started(at(0, 0));
    assert_eq!(
        sample(&mut sampler, T0, &[reading(0, Some(1), Some(1))], &ledger),
        [(0, 40_000)]
    );

    observe_fetch(&sampler, T0 + 10 * SECOND, 2, 2, 2, 0);
    let reassigned = [reading(0, None, Some(2))];
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &reassigned, &ledger),
        [(0, 50_000)]
    );
    ledger.finished(at(0, 0));
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &reassigned, &ledger),
        [(0, 0)]
    );
}

#[test]
fn a_new_assignment_forgets_previously_prefetched_records() {
    let mut sampler = BacklogSampler::new(PendingAges::default());
    let ledger = OffsetLedger::default();
    observe_fetch(&sampler, T0, 1, 2, 2, 1);
    let readings = [reading(0, None, Some(2))];
    assert_eq!(sample(&mut sampler, T0, &readings, &ledger), [(0, 0)]);
    assert_eq!(
        sample(&mut sampler, T0 + 10 * SECOND, &readings, &ledger),
        [(0, 10_000)]
    );

    observe_fetch(&sampler, T0 + 20 * SECOND, 2, 2, 2, 0);
    assert_eq!(
        sample(&mut sampler, T0 + 20 * SECOND, &readings, &ledger),
        [(0, 0)]
    );
    let later = [reading(0, None, Some(3))];
    assert_eq!(
        sample(&mut sampler, T0 + 30 * SECOND, &later, &ledger),
        [(0, 0)]
    );
    assert_eq!(
        sample(&mut sampler, T0 + 80 * SECOND, &later, &ledger),
        [(0, 50_000)]
    );
}
