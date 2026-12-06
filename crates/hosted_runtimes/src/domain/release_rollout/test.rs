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

fn attempt(n: u128, outcome: RuntimeUpdateOutcome, deferred: bool) -> RolloutAttempt {
    RolloutAttempt {
        id: Uuid::from_u128(n),
        computer: ComputerId::new_from_uuid(Uuid::from_u128(1)),
        batch: 1,
        outcome: Some(outcome),
        finished_at: None,
        fenced_at: None,
        back_online_at: None,
        deferred,
        superseded: false,
        before_image: false,
    }
}

#[test]
fn three_guest_refusals_in_a_row_exclude_a_computer() {
    let refused = attempt(1, RuntimeUpdateOutcome::Refused, false);
    let deferred = attempt(2, RuntimeUpdateOutcome::Refused, true);
    let busy = attempt(3, RuntimeUpdateOutcome::Busy, false);
    let incompatible = attempt(4, RuntimeUpdateOutcome::Incompatible, false);

    assert_eq!(exclusion(&[&refused, &refused]), None);
    // A refusal the control plane made while the computer slept is no try.
    assert_eq!(
        exclusion(&[&refused, &deferred, &refused, &refused]),
        Some(Exclusion::Refused)
    );
    assert_eq!(exclusion(&[&refused, &busy, &refused, &refused]), None);
    assert_eq!(
        exclusion(&[&busy, &incompatible]),
        Some(Exclusion::Incompatible)
    );
}

#[test]
fn refusals_before_the_computers_current_image_do_not_count() {
    let old = RolloutAttempt {
        before_image: true,
        ..attempt(1, RuntimeUpdateOutcome::Refused, false)
    };
    let refused = attempt(2, RuntimeUpdateOutcome::Refused, false);

    // Three refusals by the old image's runtime: the new image gets its tries.
    assert_eq!(exclusion(&[&old, &old, &old]), None);
    assert_eq!(exclusion(&[&old, &old, &refused, &refused]), None);
    assert_eq!(
        exclusion(&[&old, &refused, &refused, &refused]),
        Some(Exclusion::Refused)
    );
    // Nor do they back the new image off: it stands as never tried.
    assert_eq!(
        standing(false, &[&old, &old, &old], chrono::Utc::now()),
        Standing::Unstarted
    );
}

#[test]
fn an_abandoned_update_is_neither_a_try_nor_applied() {
    let refused = attempt(1, RuntimeUpdateOutcome::Refused, false);
    let abandoned = RolloutAttempt {
        finished_at: Some(chrono::Utc::now()),
        ..attempt(2, RuntimeUpdateOutcome::Abandoned, false)
    };

    assert_eq!(Disposition::of(&abandoned), Some(Disposition::Deferred));
    // It neither breaks a run of refusals nor counts as one.
    assert_eq!(
        exclusion(&[&refused, &abandoned, &refused, &refused]),
        Some(Exclusion::Refused)
    );
    assert_eq!(exclusion(&[&abandoned, &abandoned, &abandoned]), None);
    // The computer is not done: it is tried again after a backoff.
    let now = chrono::Utc::now();
    assert!(matches!(
        standing(false, &[&abandoned], now),
        Standing::Waiting(_)
    ));
    assert_eq!(
        standing(false, &[&abandoned], now + Duration::minutes(6)),
        Standing::Due
    );
}
