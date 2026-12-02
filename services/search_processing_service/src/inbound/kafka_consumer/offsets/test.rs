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
fn a_lost_partition_back_on_this_member_is_marked_from_its_new_records() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 10), None);
    ledger.skipped(at(0, 10));
    assert_eq!(ledger.take_marks(), [at(0, 11)]);

    ledger.revoked(TOPIC, 0);
    // Back here, it is read again from an earlier committed offset.
    ledger.received(at(0, 6), None);
    assert_eq!(ledger.take_marks(), [at(0, 6)]);
}

#[test]
fn records_from_before_a_loss_finish_without_marking() {
    let mut ledger = OffsetLedger::default();
    for offset in [95, 96, 97] {
        ledger.received(at(0, offset), None);
    }
    ledger.started(at(0, 95));
    assert_eq!(ledger.take_marks(), [at(0, 96)]);

    ledger.revoked(TOPIC, 0);
    ledger.finished(at(0, 95));
    assert!(
        ledger.take_marks().is_empty(),
        "another member may have committed past 96 since"
    );

    // Back here at another member's commit, 150, with 96 and 97 still queued.
    ledger.received(at(0, 150), None);
    assert_eq!(
        ledger.take_marks(),
        [at(0, 150)],
        "the queued records from before the loss don't hold the mark"
    );
    for offset in [96, 97] {
        ledger.started(at(0, offset));
        ledger.finished(at(0, offset));
    }
    assert_eq!(ledger.queued(), [at(0, 150)]);
    assert!(ledger.cut_off().is_empty());
    assert_eq!(ledger.redelivered(), [at(0, 150)]);
}

#[test]
fn a_queued_record_from_before_a_loss_holds_the_mark_where_the_partition_came_back() {
    let mut ledger = OffsetLedger::default();
    // A reread queued in a worker; it covers later rereads of its entity.
    ledger.received(at(0, 5), None);
    ledger.revoked(TOPIC, 0);

    // Back here from 5: its new delivery and a later reread are coalesced.
    ledger.received(at(0, 5), None);
    ledger.skipped(at(0, 5));
    ledger.received(at(0, 6), None);
    ledger.skipped(at(0, 6));
    assert_eq!(
        ledger.take_marks(),
        [at(0, 5)],
        "the queued reread still covers 5 and 6"
    );

    ledger.started(at(0, 5));
    ledger.finished(at(0, 5));
    assert_eq!(ledger.take_marks(), [at(0, 7)]);
}

#[test]
fn a_report_for_a_record_open_before_and_after_a_loss_is_for_the_first_delivery() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 5), None);
    ledger.started(at(0, 5));
    ledger.revoked(TOPIC, 0);
    ledger.received(at(0, 5), None);

    ledger.finished(at(0, 5));
    assert_eq!(
        ledger.queued(),
        [at(0, 5)],
        "the delivery received after the loss is still queued"
    );
    assert_eq!(ledger.take_marks(), [at(0, 5)]);

    ledger.started(at(0, 5));
    assert_eq!(ledger.take_marks(), [at(0, 6)]);
    assert_eq!(ledger.cut_off(), [at(0, 5)]);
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

#[test]
fn a_record_started_before_a_loss_is_not_a_mark_when_delivered_again() {
    let mut ledger = OffsetLedger::default();
    for offset in 10..=12 {
        ledger.received(at(0, offset), None);
    }
    ledger.started(at(0, 11));
    ledger.revoked(TOPIC, 0);

    // Back here from 10, with 11 still running in its worker. The rereads
    // coalesce behind the deliveries from before the loss.
    for offset in 10..=12 {
        ledger.received(at(0, offset), None);
    }
    for offset in [10, 12] {
        ledger.skipped(at(0, offset));
    }
    assert_eq!(
        ledger.take_marks(),
        [at(0, 10)],
        "10 from before still holds it"
    );

    for offset in [10, 12] {
        ledger.started(at(0, offset));
        ledger.finished(at(0, offset));
    }
    assert_eq!(
        ledger.take_marks(),
        [at(0, 12)],
        "11 may hang or kill its worker, so it is passed, never marked"
    );
    assert_eq!(
        ledger.cut_off(),
        [at(0, 11)],
        "a stop passes the delivery still queued behind the one running"
    );
}

#[test]
fn a_queued_record_below_where_the_partition_came_back_holds_the_mark_there() {
    let mut ledger = OffsetLedger::default();
    // A reread queued in a worker.
    ledger.received(at(0, 5), None);
    ledger.revoked(TOPIC, 0);

    // Another member committed 8; a reread of the same entity is coalesced.
    ledger.received(at(0, 8), None);
    ledger.skipped(at(0, 8));
    assert_eq!(ledger.take_marks(), [at(0, 8)], "5 still covers 8");

    ledger.started(at(0, 5));
    ledger.finished(at(0, 5));
    assert_eq!(ledger.take_marks(), [at(0, 9)]);
}

#[test]
fn a_reread_coalesced_behind_a_second_delivery_of_a_started_record_is_redelivered() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 9), None);
    ledger.received(at(0, 10), None);
    ledger.started(at(0, 10));
    assert_eq!(ledger.take_marks(), [at(0, 9)]);
    ledger.revoked(TOPIC, 0);

    // Back from 9. The new delivery of 10 is handed off behind the running
    // one, and 11, a reread of the same entity, coalesces behind it.
    for offset in 9..=11 {
        ledger.received(at(0, offset), None);
    }
    ledger.skipped(at(0, 11));
    for _ in 0..2 {
        ledger.started(at(0, 9));
        ledger.finished(at(0, 9));
    }
    assert_eq!(
        ledger.take_marks(),
        [at(0, 11)],
        "10 started, so it is passed; 11 relies on its queued delivery"
    );
}

#[test]
fn a_lost_record_with_a_delivery_still_queued_holds_the_mark_where_the_partition_came_back() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 4), None);
    ledger.received(at(0, 5), None);
    ledger.started(at(0, 5));
    assert_eq!(ledger.take_marks(), [at(0, 4)]);
    ledger.revoked(TOPIC, 0);

    // Back from 4: 5 is handed off again, queued behind the running one.
    for offset in 4..=5 {
        ledger.received(at(0, offset), None);
    }
    for _ in 0..2 {
        ledger.started(at(0, 4));
        ledger.finished(at(0, 4));
    }
    assert_eq!(ledger.take_marks(), [at(0, 6)]);
    ledger.revoked(TOPIC, 0);

    // Another member committed 8; a reread of the same entity coalesces.
    ledger.received(at(0, 8), None);
    ledger.skipped(at(0, 8));
    assert_eq!(
        ledger.take_marks(),
        [at(0, 8)],
        "5's queued delivery covers 8"
    );

    for _ in 0..2 {
        ledger.finished(at(0, 5));
        ledger.started(at(0, 5));
    }
    ledger.finished(at(0, 5));
    assert_eq!(ledger.take_marks(), [at(0, 9)]);
}

#[test]
fn a_stop_counts_records_against_the_mark_a_lost_record_holds() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 5), None);
    ledger.revoked(TOPIC, 0);

    // Another member committed 8. 8 starts and hangs; 5 is still queued.
    ledger.received(at(0, 8), None);
    ledger.received(at(0, 9), None);
    ledger.started(at(0, 8));
    assert_eq!(ledger.take_marks(), [at(0, 9)], "8 runs, so it is passed");
    assert_eq!(ledger.cut_off(), [at(0, 8)]);
    assert_eq!(ledger.redelivered(), [at(0, 9)]);
}

#[test]
fn a_stop_counts_records_from_before_a_loss_past_where_the_partition_came_back() {
    let mut ledger = OffsetLedger::default();
    for offset in 9..=12 {
        ledger.received(at(0, offset), None);
    }
    ledger.started(at(0, 10));
    ledger.started(at(0, 11));
    assert_eq!(ledger.take_marks(), [at(0, 9)]);
    ledger.revoked(TOPIC, 0);

    // Back from 9; 11 and 12 are not delivered again yet.
    ledger.started(at(0, 9));
    ledger.finished(at(0, 9));
    ledger.received(at(0, 9), None);
    ledger.received(at(0, 10), None);
    ledger.started(at(0, 9));
    ledger.finished(at(0, 9));
    assert_eq!(ledger.take_marks(), [at(0, 12)], "10 and 11 run; 12 waits");
    assert_eq!(ledger.cut_off(), [at(0, 10), at(0, 11)]);
    assert_eq!(ledger.redelivered(), [at(0, 12)]);
}

#[test]
fn a_record_from_before_a_loss_still_running_past_the_newest_received_is_not_a_mark() {
    let mut ledger = OffsetLedger::default();
    ledger.received(at(0, 100), None);
    ledger.received(at(0, 101), None);
    ledger.started(at(0, 101));
    assert_eq!(ledger.take_marks(), [at(0, 100)]);
    ledger.revoked(TOPIC, 0);

    ledger.started(at(0, 100));
    ledger.finished(at(0, 100));
    ledger.received(at(0, 100), None);
    ledger.skipped(at(0, 100));
    assert_eq!(ledger.take_marks(), [at(0, 102)]);
}
