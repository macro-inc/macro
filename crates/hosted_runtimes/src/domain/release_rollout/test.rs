use super::*;

#[test]
fn retries_wait_five_minutes_doubling_to_an_hour() {
    assert_eq!(retry_delay(1), Duration::minutes(5));
    assert_eq!(retry_delay(2), Duration::minutes(10));
    assert_eq!(retry_delay(3), Duration::minutes(20));
    assert_eq!(retry_delay(4), Duration::minutes(40));
    assert_eq!(retry_delay(5), Duration::hours(1));
    assert_eq!(retry_delay(u32::MAX), Duration::hours(1));
}

#[test]
fn p95_is_the_nearest_rank() {
    assert_eq!(p95(vec![]), None);
    assert_eq!(p95(vec![7]), Some(7));
    assert_eq!(p95((1..=20).collect()), Some(19));
    assert_eq!(p95((1..=100).rev().collect()), Some(95));
}

fn attempt(n: u128, outcome: RuntimeUpdateOutcome, deferred: bool) -> RolloutAttempt {
    RolloutAttempt {
        id: Uuid::from_u128(n),
        computer: ComputerId::new_from_uuid(Uuid::from_u128(1)),
        batch: 1,
        kind: RuntimeUpdateKind::Update,
        outcome: Some(outcome),
        finished_at: None,
        fenced_at: None,
        back_online_at: None,
        deferred,
        superseded: false,
    }
}

#[test]
fn three_refusals_before_the_fence_in_a_row_exclude_a_computer() {
    let refused = attempt(1, RuntimeUpdateOutcome::Refused, false);
    let deferred = attempt(2, RuntimeUpdateOutcome::Refused, true);
    let busy = attempt(3, RuntimeUpdateOutcome::Busy, false);
    let incompatible = attempt(4, RuntimeUpdateOutcome::Incompatible, false);
    // An image older than the busy result times out its drain after the
    // fence as a plain refusal.
    let drain_timeout = RolloutAttempt {
        fenced_at: Some(chrono::DateTime::UNIX_EPOCH),
        ..attempt(5, RuntimeUpdateOutcome::Refused, false)
    };

    assert_eq!(exclusion(&[&refused, &refused]), None);
    // A refusal the control plane made while the computer slept is no try.
    assert_eq!(
        exclusion(&[&refused, &deferred, &refused, &refused]),
        Some(Exclusion::Refused)
    );
    assert_eq!(exclusion(&[&refused, &busy, &refused, &refused]), None);
    assert_eq!(
        exclusion(&[&drain_timeout, &drain_timeout, &drain_timeout]),
        None
    );
    assert_eq!(
        exclusion(&[&refused, &drain_timeout, &refused, &refused]),
        None
    );
    assert_eq!(
        exclusion(&[&busy, &incompatible]),
        Some(Exclusion::Incompatible)
    );
}
