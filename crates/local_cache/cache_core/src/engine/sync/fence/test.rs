use super::*;

fn key(id: &str) -> EntityKey<'static> {
    EntityKey(format!("GraphqlSoupEmailThread:{id}").into())
}

#[test]
fn nothing_is_fenced_before_the_first_run() {
    let mut fence = SyncFence::default();
    fence.fence([key("a")]);
    fence.begin();
    assert!(!fence.holds(&key("a")));
}

#[test]
fn a_record_is_held_until_a_run_begun_after_it_completes() {
    let mut fence = SyncFence::default();
    fence.begin();
    fence.fence([key("during")]);
    // The run it was fenced during completes: a lagging page of the next
    // run could still predate it.
    fence.complete();
    assert!(fence.holds(&key("during")));

    // Fenced between runs too.
    fence.fence([key("between")]);
    fence.begin();
    assert!(fence.holds(&key("during")) && fence.holds(&key("between")));
    fence.complete();
    assert!(!fence.holds(&key("during")) && !fence.holds(&key("between")));
}

#[test]
fn a_run_that_stops_before_completing_releases_nothing() {
    let mut fence = SyncFence::default();
    fence.begin();
    fence.fence([key("a")]);
    // The run stops; the next one begins and completes.
    fence.begin();
    assert!(fence.holds(&key("a")));
    fence.complete();
    assert!(!fence.holds(&key("a")));
}

// 2026-11-01T00:00:00Z
const EDIT_MS: i64 = 1_793_577_600_000;

#[test]
fn an_edit_fenced_long_before_the_next_run_does_not_hold_it() {
    let mut fence = SyncFence::default();
    fence.begin_at(EDIT_MS - 1_000);
    fence.complete();
    fence.fence_at([key("a")], EDIT_MS);
    // The next run begins an hour later: its pages may carry a newer change
    // from another device, which it must write.
    fence.begin_at(EDIT_MS + 3_600_000);
    assert!(!fence.holds(&key("a")));
}

#[test]
fn an_edit_fenced_just_before_the_next_run_holds_it() {
    let mut fence = SyncFence::default();
    fence.begin_at(EDIT_MS - 1_000);
    fence.complete();
    fence.fence_at([key("a")], EDIT_MS);
    // A stream begun seconds after the edit can read a replica that lags it.
    fence.begin_at(EDIT_MS + 5_000);
    assert!(fence.holds(&key("a")));
    fence.complete();
    assert!(!fence.holds(&key("a")));
}

#[test]
fn a_run_that_never_completed_carries_nothing_old_into_a_later_one() {
    let mut fence = SyncFence::default();
    fence.begin_at(EDIT_MS - 1_000);
    fence.fence_at([key("a")], EDIT_MS);
    // A run begun just after the edit stops before completing.
    fence.begin_at(EDIT_MS + 5_000);
    assert!(fence.holds(&key("a")));
    // The next one begins an hour later.
    fence.begin_at(EDIT_MS + 3_600_000);
    assert!(!fence.holds(&key("a")));
}
