use super::*;

fn at(seconds: i64) -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000 + seconds, 0).unwrap()
}

fn queued(send_time: DateTime<Utc>) -> ParentSchedule {
    ParentSchedule {
        send_time,
        sent: false,
        delivery_status: "ready".to_string(),
    }
}

#[test]
fn a_reply_waits_while_its_parent_is_still_being_sent() {
    assert!(waits_for_parent(Some(&queued(at(0))), at(3), at(4)));
}

#[test]
fn a_reply_waits_at_most_one_delivery_lease_past_its_parents_send_time() {
    let lease = i64::from(DELIVERY_LEASE_SECONDS);
    assert!(waits_for_parent(Some(&queued(at(0))), at(3), at(lease - 1)));
    assert!(!waits_for_parent(Some(&queued(at(0))), at(3), at(lease)));
}

#[test]
fn a_reply_goes_at_once_when_its_parent_was_sent_cancelled_failed_or_is_unconfirmed() {
    let sent = ParentSchedule {
        sent: true,
        ..queued(at(0))
    };
    let failed = ParentSchedule {
        delivery_status: "failed".to_string(),
        ..queued(at(0))
    };
    let unconfirmed = ParentSchedule {
        delivery_status: "unconfirmed".to_string(),
        ..queued(at(0))
    };
    for parent in [Some(&sent), None, Some(&failed), Some(&unconfirmed)] {
        assert!(!waits_for_parent(parent, at(3), at(4)));
    }
}

#[test]
fn a_reply_never_waits_for_a_parent_scheduled_after_it() {
    assert!(!waits_for_parent(Some(&queued(at(60))), at(3), at(4)));
}
