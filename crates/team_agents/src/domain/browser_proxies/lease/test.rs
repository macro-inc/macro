use chrono::{DateTime, Duration, TimeZone, Utc};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::*;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap()
}

fn agent(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@agents.macro.invalid"))
        .unwrap()
        .into_owned()
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn free(n: u128, country: ProxyCountry) -> FreeProxy {
    FreeProxy { id: id(n), country }
}

fn proxy(n: u128, country: ProxyCountry) -> PoolProxy {
    PoolProxy {
        id: id(n),
        country,
        status: ProxyStatus::Healthy,
        expires_at: None,
        generation: 1,
        lease: None,
    }
}

fn waiter(name: &str, country: ProxyCountry) -> Waiter {
    Waiter {
        agent: agent(name),
        country,
        last_proxy: None,
        newest: None,
    }
}

const US: ProxyCountry = ProxyCountry::US;
const DE: ProxyCountry = ProxyCountry::DE;

#[test]
fn a_proxy_is_usable_while_healthy_and_unexpired() {
    let mut expiring = proxy(1, US);
    expiring.expires_at = Some(now());
    assert!(!expiring.usable(now()));
    assert!(expiring.lapses(now()));
    assert!(expiring.usable(now() - Duration::seconds(1)));
    assert!(!expiring.lapses(now() - Duration::seconds(1)));

    // An expired bad proxy lapses too, so a recheck never revives it; a
    // lapsed one is done.
    for (status, lapses) in [(ProxyStatus::Bad, true), (ProxyStatus::Lapsed, false)] {
        let mut unusable = proxy(1, US);
        unusable.status = status;
        unusable.expires_at = Some(now() - Duration::hours(1));
        assert!(!unusable.usable(now()));
        assert_eq!(unusable.lapses(now()), lapses);
    }

    let mut leased = proxy(1, US);
    leased.lease = Some(PoolLease {
        agent: agent("a"),
        renewed_at: now(),
    });
    assert!(leased.usable(now()));
    assert!(!leased.free(now()));
    assert_eq!(
        free_proxies(&[leased, proxy(2, DE)], now()),
        vec![free(2, DE)]
    );
}

#[test]
fn a_free_proxy_in_the_country_wins_then_the_last_one_then_the_oldest() {
    let pool = [free(1, DE), free(2, US), free(3, US)];
    assert_eq!(
        choose_free(&pool, US, None, Fallback::AnyCountry),
        Some(free(2, US))
    );
    assert_eq!(
        choose_free(&pool, US, Some(id(3)), Fallback::AnyCountry),
        Some(free(3, US))
    );
    // The last proxy counts only among the country's.
    assert_eq!(
        choose_free(&pool, US, Some(id(1)), Fallback::AnyCountry),
        Some(free(2, US))
    );
    assert_eq!(
        choose_free(
            &[free(1, DE), free(2, DE)],
            US,
            Some(id(2)),
            Fallback::AnyCountry
        ),
        Some(free(2, DE))
    );
    assert_eq!(
        choose_free(&[free(1, DE)], US, None, Fallback::AnyCountry),
        Some(free(1, DE))
    );
    assert_eq!(
        choose_free(&[free(1, DE)], US, None, Fallback::SameCountryOnly),
        None
    );
    assert_eq!(choose_free(&[], US, None, Fallback::AnyCountry), None);
}

#[test]
fn a_new_lease_is_a_move_only_right_after_losing_one_for_the_proxy_or_country() {
    use BrowserNetworkEventKind as Kind;
    use BrowserNetworkEventReason as Reason;
    for reason in [Reason::Bad, Reason::Lapsed, Reason::Country] {
        assert_eq!(
            moved_for(Some(NewestEvent {
                kind: Kind::Released,
                reason: Some(reason)
            })),
            Some(reason)
        );
    }
    for reason in [
        Reason::NoneFree,
        Reason::Unreachable,
        Reason::ProbeFailed,
        Reason::ForwarderExited,
        Reason::Stale,
        Reason::PausedGrace,
    ] {
        assert_eq!(
            moved_for(Some(NewestEvent {
                kind: Kind::Released,
                reason: Some(reason)
            })),
            None
        );
    }
    for kind in [Kind::Leased, Kind::Moved, Kind::Direct] {
        assert_eq!(
            moved_for(Some(NewestEvent {
                kind,
                reason: Some(Reason::Bad)
            })),
            None
        );
    }
    assert_eq!(
        moved_for(Some(NewestEvent {
            kind: Kind::Released,
            reason: None
        })),
        None
    );
    assert_eq!(moved_for(None), None);
}

#[test]
fn the_line_is_served_in_order_until_no_proxy_is_free() {
    let mut first = waiter("first", DE);
    first.newest = Some(NewestEvent {
        kind: BrowserNetworkEventKind::Released,
        reason: Some(BrowserNetworkEventReason::Bad),
    });
    let mut second = waiter("second", US);
    second.last_proxy = Some(id(3));
    let third = waiter("third", US);

    let (assigned, left) = serve_line(
        [first, second, third],
        vec![free(1, US), free(2, DE), free(3, US)],
    );
    assert_eq!(
        assigned,
        vec![
            Assignment {
                agent: agent("first"),
                proxy: free(2, DE),
                moved_for: Some(BrowserNetworkEventReason::Bad),
            },
            Assignment {
                agent: agent("second"),
                proxy: free(3, US),
                moved_for: None,
            },
            Assignment {
                agent: agent("third"),
                proxy: free(1, US),
                moved_for: None,
            },
        ]
    );
    assert!(left.is_empty());

    let (assigned, left) = serve_line([waiter("a", US), waiter("b", US)], vec![free(1, DE)]);
    assert_eq!(assigned.len(), 1);
    assert_eq!(assigned[0].agent, agent("a"));
    assert!(left.is_empty());

    let (assigned, left) = serve_line(Vec::new(), vec![free(1, DE)]);
    assert!(assigned.is_empty());
    assert_eq!(left, vec![free(1, DE)]);
}

#[test]
fn a_lease_moves_to_its_country_only_when_one_is_free_there() {
    assert_eq!(settle(None, US, &[free(1, US)]), LeaseDecision::Wait);
    assert_eq!(settle(Some(US), US, &[free(1, US)]), LeaseDecision::Keep);
    assert_eq!(settle(Some(DE), US, &[free(1, DE)]), LeaseDecision::Keep);
    assert_eq!(settle(Some(DE), US, &[]), LeaseDecision::Keep);
    assert_eq!(
        settle(Some(DE), US, &[free(1, DE), free(2, US)]),
        LeaseDecision::Move(free(2, US))
    );
}

#[test]
fn a_renewal_is_kept_only_for_the_lease_held_now() {
    let asked = |proxy_id, generation| RenewLease {
        proxy_id,
        generation,
        fallback: None,
    };
    assert_eq!(
        renewal(&asked(Some(id(1)), Some(4)), Some((id(1), 4))),
        LeaseRenewal::Kept
    );
    assert_eq!(
        renewal(&asked(Some(id(1)), Some(3)), Some((id(1), 4))),
        LeaseRenewal::Changed
    );
    assert_eq!(
        renewal(&asked(Some(id(2)), Some(4)), Some((id(1), 4))),
        LeaseRenewal::Changed
    );
    assert_eq!(
        renewal(&asked(None, None), Some((id(1), 4))),
        LeaseRenewal::Changed
    );
    assert_eq!(
        renewal(&asked(Some(id(1)), Some(4)), None),
        LeaseRenewal::None
    );
    assert_eq!(renewal(&asked(None, None), None), LeaseRenewal::None);
}

#[test]
fn the_second_failed_check_in_a_row_makes_a_proxy_bad() {
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 0, false, CheckWeight::Routine),
        CheckOutcome::Failed { failures: 1 }
    );
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 1, false, CheckWeight::Routine),
        CheckOutcome::Bad { failures: 2 }
    );
}

#[test]
fn a_proxy_goes_bad_after_its_strikes_or_one_conclusive_failure() {
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 2, true, CheckWeight::Routine),
        CheckOutcome::Passed
    );
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 2, true, CheckWeight::Conclusive),
        CheckOutcome::Passed
    );
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 0, false, CheckWeight::Routine),
        CheckOutcome::Failed { failures: 1 }
    );
    assert_eq!(
        judge_check(
            ProxyStatus::Healthy,
            BAD_AFTER_FAILURES - 2,
            false,
            CheckWeight::Routine
        ),
        CheckOutcome::Failed {
            failures: BAD_AFTER_FAILURES - 1
        }
    );
    assert_eq!(
        judge_check(
            ProxyStatus::Healthy,
            BAD_AFTER_FAILURES - 1,
            false,
            CheckWeight::Routine
        ),
        CheckOutcome::Bad {
            failures: BAD_AFTER_FAILURES
        }
    );
    assert_eq!(
        judge_check(ProxyStatus::Healthy, 0, false, CheckWeight::Conclusive),
        CheckOutcome::Bad { failures: 1 }
    );
    assert_eq!(
        judge_check(ProxyStatus::Healthy, i16::MAX, false, CheckWeight::Routine),
        CheckOutcome::Bad { failures: i16::MAX }
    );
}

#[test]
fn a_round_lapses_expired_proxies_and_finds_unrenewed_leases_oldest_first() {
    let lease = |name: &str, ago: Duration| {
        Some(PoolLease {
            agent: agent(name),
            renewed_at: now() - ago,
        })
    };
    let mut lapsing = proxy(1, US);
    lapsing.expires_at = Some(now());
    lapsing.lease = lease("lapsing", Duration::hours(2));
    let mut fresh = proxy(2, US);
    fresh.lease = lease("fresh", LEASE_STALE_AFTER);
    let mut stale = proxy(3, US);
    stale.lease = lease("stale", LEASE_STALE_AFTER + Duration::seconds(1));
    let mut asleep = proxy(4, DE);
    asleep.lease = lease("asleep", PAUSED_GRACE + Duration::seconds(1));
    let mut bad = proxy(5, US);
    bad.status = ProxyStatus::Bad;
    bad.expires_at = Some(now() - Duration::hours(1));

    assert_eq!(
        round(&[lapsing, fresh, stale, asleep, bad], now()),
        vec![
            RoundAction::Lapse(id(1)),
            RoundAction::Lapse(id(5)),
            RoundAction::Stale(StaleLease {
                agent: agent("asleep"),
                proxy_id: id(4),
                generation: 1,
                renewed_at: now() - PAUSED_GRACE - Duration::seconds(1),
                past_grace: true,
            }),
            RoundAction::Stale(StaleLease {
                agent: agent("stale"),
                proxy_id: id(3),
                generation: 1,
                renewed_at: now() - LEASE_STALE_AFTER - Duration::seconds(1),
                past_grace: false,
            }),
        ]
    );
    assert!(round(&[], now()).is_empty());
}

#[test]
fn a_sleeping_computer_keeps_its_lease_through_the_grace_window() {
    let stale = |past_grace| StaleLease {
        agent: agent("a"),
        proxy_id: id(1),
        generation: 1,
        renewed_at: now(),
        past_grace,
    };
    assert_eq!(
        stale_action(&stale(false), ComputerPause::Paused),
        StaleAction::Keep
    );
    assert_eq!(
        stale_action(&stale(true), ComputerPause::Paused),
        StaleAction::Release(BrowserNetworkEventReason::PausedGrace)
    );
    for past_grace in [false, true] {
        assert_eq!(
            stale_action(&stale(past_grace), ComputerPause::NotPaused),
            StaleAction::Release(BrowserNetworkEventReason::Stale)
        );
    }
}

#[test]
fn an_import_adds_revives_replaces_or_leaves_a_proxy() {
    assert_eq!(import_action(Listed::New), ImportAction::Add);
    assert_eq!(import_action(Listed::Changed), ImportAction::Replace);
    assert_eq!(
        import_action(Listed::Same(ProxyStatus::Bad)),
        ImportAction::Revive
    );
    assert_eq!(
        import_action(Listed::Same(ProxyStatus::Healthy)),
        ImportAction::Unchanged
    );
    assert_eq!(
        import_action(Listed::Same(ProxyStatus::Lapsed)),
        ImportAction::Unchanged
    );
}

#[test]
fn a_fallback_is_written_once_by_its_id_and_a_return_to_residential_once() {
    let event = |kind, reason| Some(NewestEvent { kind, reason });
    let direct = |reason| event(BrowserNetworkEventKind::Direct, Some(reason));
    let fallback = Observation::Fallback {
        reason: FallbackReason::Unreachable,
        id: id(1),
    };

    // Whatever the newest event, a fallback not yet recorded is written once.
    for newest in [
        None,
        direct(BrowserNetworkEventReason::Unreachable),
        direct(BrowserNetworkEventReason::NoneFree),
        event(
            BrowserNetworkEventKind::Moved,
            Some(BrowserNetworkEventReason::Bad),
        ),
    ] {
        assert_eq!(
            observation_event(newest, false, fallback),
            direct(BrowserNetworkEventReason::Unreachable)
        );
        assert_eq!(observation_event(newest, true, fallback), None);
    }

    let resumed = event(BrowserNetworkEventKind::Resumed, None);
    for reason in [
        BrowserNetworkEventReason::Unreachable,
        BrowserNetworkEventReason::ProbeFailed,
        BrowserNetworkEventReason::ForwarderExited,
    ] {
        assert_eq!(
            observation_event(direct(reason), false, Observation::Residential),
            resumed
        );
    }
    // Macro's own direct ends with a lease, not a return.
    assert_eq!(
        observation_event(
            direct(BrowserNetworkEventReason::NoneFree),
            false,
            Observation::Residential
        ),
        None
    );
    assert_eq!(
        observation_event(resumed, false, Observation::Residential),
        None
    );
    assert_eq!(
        observation_event(
            event(BrowserNetworkEventKind::Leased, None),
            false,
            Observation::Residential
        ),
        None
    );
    assert_eq!(
        observation_event(None, false, Observation::Residential),
        None
    );
}

#[test]
fn a_renewal_keeps_what_the_sweep_would_keep() {
    for pause in [ComputerPause::Paused, ComputerPause::NotPaused] {
        assert_eq!(
            renewal_verdict(LeaseAge::Fresh, pause),
            RenewalVerdict::Keep
        );
        assert_eq!(
            renewal_verdict(LeaseAge::PastGrace, pause),
            RenewalVerdict::End(BrowserNetworkEventReason::PausedGrace)
        );
    }
    assert_eq!(
        renewal_verdict(LeaseAge::Overdue, ComputerPause::Paused),
        RenewalVerdict::Keep
    );
    assert_eq!(
        renewal_verdict(LeaseAge::Overdue, ComputerPause::NotPaused),
        RenewalVerdict::End(BrowserNetworkEventReason::Stale)
    );
}

#[test]
fn a_lease_is_valid_until_its_provider_expiry_and_never_less_than_none() {
    assert_eq!(valid_for(None, now()), None);
    assert_eq!(
        valid_for(Some(now() + Duration::minutes(5)), now()),
        Some(Duration::minutes(5))
    );
    assert_eq!(
        valid_for(Some(now() - Duration::minutes(5)), now()),
        Some(Duration::zero())
    );
}

#[test]
fn a_batch_that_fails_as_a_whole_is_a_shared_outage() {
    assert!(shared_outage(0, SHARED_OUTAGE_FAILURES));
    assert!(!shared_outage(0, SHARED_OUTAGE_FAILURES - 1));
    assert!(!shared_outage(1, SHARED_OUTAGE_FAILURES + 5));
    assert!(!shared_outage(0, 0));
}

#[test]
fn a_lease_is_fresh_then_overdue_then_past_the_grace() {
    assert_eq!(lease_age(now(), now()), LeaseAge::Fresh);
    assert_eq!(lease_age(now() - LEASE_STALE_AFTER, now()), LeaseAge::Fresh);
    assert_eq!(
        lease_age(now() - LEASE_STALE_AFTER - Duration::seconds(1), now()),
        LeaseAge::Overdue
    );
    assert_eq!(lease_age(now() - PAUSED_GRACE, now()), LeaseAge::Overdue);
    assert_eq!(
        lease_age(now() - PAUSED_GRACE - Duration::seconds(1), now()),
        LeaseAge::PastGrace
    );
}

#[test]
fn a_bad_proxy_that_passes_comes_back_and_a_lapsed_one_never_does() {
    for weight in [CheckWeight::Routine, CheckWeight::Conclusive] {
        assert_eq!(
            judge_check(ProxyStatus::Bad, 3, true, weight),
            CheckOutcome::Revived
        );
        assert_eq!(
            judge_check(ProxyStatus::Bad, 3, false, weight),
            CheckOutcome::StillBad
        );
        assert_eq!(
            judge_check(ProxyStatus::Lapsed, 0, true, weight),
            CheckOutcome::StillBad
        );
    }
}
