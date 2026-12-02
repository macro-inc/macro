use super::*;

const TOPIC: &str = "macro.email";

fn at(partition: i32, offset: i64) -> RecordPosition {
    RecordPosition {
        topic: TOPIC,
        partition,
        offset,
    }
}

#[test]
fn the_mark_stays_at_the_first_queued_record_even_after_later_ones_finish() {
    let mut ledger = OffsetLedger::default();
    for offset in 10..=12 {
        ledger.received(at(0, offset), None);
    }
    ledger.started(at(0, 12));
    ledger.finished(at(0, 12));
    ledger.started(at(0, 11));
    ledger.finished(at(0, 11));

    assert_eq!(ledger.take_marks(), [at(0, 10)]);

    ledger.started(at(0, 10));
    ledger.finished(at(0, 10));
    assert_eq!(
        ledger.take_marks(),
        [at(0, 13)],
        "with nothing queued, the mark passes the newest record received"
    );
    assert!(ledger.take_marks().is_empty(), "nothing changed since");
}

#[test]
fn the_mark_passes_a_record_a_worker_started() {
    let mut ledger = OffsetLedger::default();
    for offset in [20, 21, 22] {
        ledger.received(at(0, offset), None);
    }
    ledger.report(WorkerReport::Started(at(0, 20)));

    assert_eq!(
        ledger.take_marks(),
        [at(0, 21)],
        "offset 20 may hang or die with its worker; 21 and 22 are still queued"
    );
    assert_eq!(ledger.started_unfinished(), [at(0, 20)]);
    assert_eq!(ledger.cut_off(), [at(0, 20)]);
    assert_eq!(ledger.queued(), [at(0, 21), at(0, 22)]);
}

#[test]
fn a_started_record_after_a_queued_one_is_redelivered_not_cut_off() {
    let mut ledger = OffsetLedger::default();
    for offset in [1, 2, 3] {
        ledger.received(at(0, offset), None);
    }
    ledger.started(at(0, 1));
    ledger.started(at(0, 3));

    assert_eq!(ledger.take_marks(), [at(0, 2)]);
    assert_eq!(
        ledger.cut_off(),
        [at(0, 1)],
        "3 follows queued 2, so the mark replays it"
    );
}

#[test]
fn each_partition_is_marked_on_its_own() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 5), None);
    ledger.received(at(1, 7), None);
    ledger.started(at(1, 7));

    assert_eq!(ledger.take_marks(), [at(0, 5), at(1, 8)]);
}

#[test]
fn a_record_delivered_twice_is_never_marked_while_one_delivery_runs() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 3), None);
    ledger.received(at(0, 3), None);
    ledger.received(at(0, 4), None);
    ledger.started(at(0, 3));

    assert_eq!(
        ledger.take_marks(),
        [at(0, 4)],
        "offset 3 has a started delivery; Kafka cannot replay only its queued one"
    );

    ledger.finished(at(0, 3));
    assert!(
        ledger.take_marks().is_empty(),
        "the second delivery of 3 is queued again, but a mark never moves back"
    );

    ledger.started(at(0, 3));
    ledger.finished(at(0, 3));
    assert_eq!(ledger.queued(), [at(0, 4)]);
    assert!(ledger.started_unfinished().is_empty());
}

#[test]
fn a_refused_mark_lets_a_partition_back_on_this_member_mark_lower() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 10), None);
    ledger.skipped(at(0, 10));
    let marks = ledger.take_marks();
    assert_eq!(marks, [at(0, 11)]);
    // The partition had moved to another member, so the client refused it.
    ledger.mark_refused(at(0, 11));

    // Back here, it is read again from an earlier committed offset.
    ledger.received(at(0, 6), None);
    assert_eq!(ledger.take_marks(), [at(0, 6)]);
}

#[test]
fn a_refusal_of_an_older_mark_keeps_the_newer_one() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 10), None);
    ledger.skipped(at(0, 10));
    assert_eq!(ledger.take_marks(), [at(0, 11)]);
    ledger.mark_refused(at(0, 4));

    ledger.received(at(0, 6), None);
    assert!(ledger.take_marks().is_empty(), "the mark at 11 stands");
}

#[test]
fn a_record_queued_again_below_the_mark_does_not_hide_a_cut_off_one() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 3), None);
    ledger.received(at(0, 3), None);
    ledger.received(at(0, 4), None);
    ledger.received(at(0, 5), None);
    ledger.started(at(0, 3));
    ledger.started(at(0, 4));
    assert_eq!(ledger.take_marks(), [at(0, 5)]);

    // The started delivery of 3 finishes, leaving its second one queued.
    ledger.finished(at(0, 3));
    assert!(ledger.take_marks().is_empty(), "a mark never moves back");

    assert_eq!(ledger.cut_off(), [at(0, 4)]);
    assert_eq!(ledger.redelivered(), [at(0, 5)]);
}

#[test]
fn a_record_skipped_at_handoff_leaves_a_started_delivery_started() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 7), None);
    ledger.started(at(0, 7));
    ledger.received(at(0, 7), None);
    ledger.skipped(at(0, 7));

    assert_eq!(ledger.started_unfinished(), [at(0, 7)]);
    assert_eq!(ledger.take_marks(), [at(0, 8)]);
}

#[test]
fn a_gap_in_offsets_moves_the_mark_to_the_next_record_received() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 2), None);
    ledger.skipped(at(0, 2));
    assert_eq!(ledger.take_marks(), [at(0, 3)]);

    // Offsets 3 to 8 are transaction markers or compacted away.
    ledger.received(at(0, 9), None);
    assert_eq!(ledger.take_marks(), [at(0, 9)]);
}

#[test]
fn reports_for_unknown_records_change_nothing() {
    let mut ledger = OffsetLedger::default();
    ledger.finished(at(0, 1));
    ledger.started(at(0, 1));
    ledger.received(at(0, 2), None);
    ledger.finished(at(0, 1));

    assert_eq!(ledger.take_marks(), [at(0, 2)]);
}

#[test]
fn positions_read_as_topic_partition_and_offset() {
    assert_eq!(at(3, 42).to_string(), "macro.email/3@42");
}
