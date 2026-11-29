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
