use super::*;

fn owner(email: &str) -> Owner {
    MacroUserIdStr::try_from_email(email).unwrap()
}

#[test]
fn an_owner_holds_at_most_the_cap_and_a_finished_call_gives_its_slot_back() {
    let limits = CallLimits::default();
    let alice = owner("alice@example.com");

    let slots: Vec<InFlightSlot> = (0..MAX_CALLS_IN_FLIGHT)
        .map(|_| limits.start(&alice).unwrap())
        .collect();
    assert_eq!(slots.last().unwrap().held, MAX_CALLS_IN_FLIGHT);
    assert!(limits.start(&alice).is_none());
    // Another owner's calls are counted apart.
    assert_eq!(limits.start(&owner("bob@example.com")).unwrap().held, 1);

    drop(slots);
    assert_eq!(limits.start(&alice).unwrap().held, 1);
    // No owner is kept once its calls end.
    assert!(limits.in_flight.borrow().is_empty());
}

#[test]
fn a_hung_up_call_frees_its_live_slot_until_the_draining_cap_is_full() {
    let limits = CallLimits::default();
    let alice = owner("alice@example.com");
    let held = |limits: &CallLimits| limits.in_flight.borrow().get(&alice).copied();

    // Interrupted answers keep draining but free their live slots.
    let mut draining = Vec::new();
    for _ in 0..MAX_CALLS_DRAINING {
        let mut slot = limits.start(&alice).unwrap();
        slot.drain();
        slot.drain();
        draining.push(slot);
    }
    assert_eq!(
        held(&limits),
        Some(Held {
            live: 0,
            draining: MAX_CALLS_DRAINING
        })
    );
    // With the draining cap full, no new call starts, live slots free or not.
    assert!(limits.start(&alice).is_none());

    // A drain that ends lets one call through again.
    draining.pop();
    let mut live = limits.start(&alice).unwrap();
    assert_eq!(live.held, 1);
    live.drain();
    assert!(limits.start(&alice).is_none());

    drop((draining, live));
    assert_eq!(held(&limits), None);
}

#[test]
fn count_tokens_allows_a_burst_then_one_call_an_interval() {
    let limits = CallLimits::default();
    let alice = owner("alice@example.com");
    let start = Instant::now();

    for _ in 0..COUNT_TOKENS_BURST {
        assert_eq!(limits.pace_count_tokens_at(&alice, start), Ok(()));
    }
    assert_eq!(
        limits.pace_count_tokens_at(&alice, start),
        Err(COUNT_TOKENS_INTERVAL)
    );
    // Another owner has its own burst.
    assert_eq!(
        limits.pace_count_tokens_at(&owner("bob@example.com"), start),
        Ok(())
    );

    let later = start + COUNT_TOKENS_INTERVAL;
    assert_eq!(limits.pace_count_tokens_at(&alice, later), Ok(()));
    assert!(limits.pace_count_tokens_at(&alice, later).is_err());

    // A bucket that refilled is forgotten.
    let refilled = later + COUNT_TOKENS_INTERVAL * u32::from(COUNT_TOKENS_BURST);
    assert_eq!(limits.pace_count_tokens_at(&alice, refilled), Ok(()));
    assert_eq!(limits.count_tokens.lock().unwrap().len(), 1);
}
