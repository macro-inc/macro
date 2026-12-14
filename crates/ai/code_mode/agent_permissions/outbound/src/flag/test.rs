use super::*;
use feature_flags_core::{FlagSnapshot, FlagValue};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// Serves `on`, a failure (`down`) or no answer at all (`hang`), after
/// `delay_ms`, and counts how often it is asked.
#[derive(Default)]
struct Counted {
    on: AtomicBool,
    down: AtomicBool,
    hang: AtomicBool,
    delay_ms: AtomicU64,
    reads: AtomicUsize,
}

/// The flag client the cache owns, sharing [`Counted`] with the test.
struct Handle(Arc<Counted>);

impl FeatureFlags for Handle {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        let this = &self.0;
        this.reads.fetch_add(1, Ordering::SeqCst);
        let delay = this.delay_ms.load(Ordering::SeqCst);
        if delay > 0 {
            tokio::time::sleep(Duration::from_millis(delay)).await;
        }
        if this.hang.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        if this.down.load(Ordering::SeqCst) {
            return Err(rootcause::report!("posthog is down").into_dynamic());
        }
        Ok(FlagSnapshot::new([(
            AGENT_PERMISSIONS_FLAG.into(),
            FlagValue::Boolean(this.on.load(Ordering::SeqCst)),
        )]))
    }
}

fn person(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{name}@example.com")).unwrap()
}

fn counted(on: bool) -> (Arc<Counted>, PermissionsFlag<Handle>) {
    let flags = Arc::new(Counted::default());
    flags.on.store(on, Ordering::SeqCst);
    (
        Arc::clone(&flags),
        PermissionsFlag::new(Some(Handle(flags))),
    )
}

impl<Flags> PermissionsFlag<Flags> {
    /// Wait for every background refresh in flight to finish.
    async fn refreshed(&self) {
        self.refreshes.close();
        self.refreshes.wait().await;
        self.refreshes.reopen();
    }
}

/// `flag.enabled(user)` and how long it took.
async fn timed(flag: &PermissionsFlag<Handle>, user: &MacroUserIdStr<'static>) -> (bool, Duration) {
    let started = Instant::now();
    let answer = flag.enabled(user).await;
    (answer, started.elapsed())
}

#[tokio::test(start_paused = true)]
async fn posthog_is_read_once_per_person_per_ttl() {
    let (flags, flag) = counted(false);
    let alice = person("alice");
    let bob = person("bob");
    for _ in 0..5 {
        assert!(!flag.enabled(&alice).await);
    }
    assert_eq!(flags.reads.load(Ordering::SeqCst), 1);
    assert!(!flag.enabled(&bob).await);
    assert_eq!(flags.reads.load(Ordering::SeqCst), 2);

    flags.on.store(true, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL - Duration::from_secs(1)).await;
    assert!(!flag.enabled(&alice).await, "still the cached answer");
    flag.refreshed().await;
    assert_eq!(
        flags.reads.load(Ordering::SeqCst),
        2,
        "no refresh before the TTL"
    );
}

#[tokio::test(start_paused = true)]
async fn a_known_person_is_answered_at_once_while_posthog_hangs() {
    let (flags, flag) = counted(true);
    let alice = person("alice");
    assert!(flag.enabled(&alice).await);
    flags.hang.store(true, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL).await;

    for _ in 0..5 {
        let (answer, took) = timed(&flag, &alice).await;
        assert!(answer, "the last value while the refresh runs");
        assert_eq!(took, Duration::ZERO, "never waits on PostHog");
    }
    assert_eq!(flag.refreshes.len(), 1, "one background refresh in flight");

    // The refresh gives up after FLAG_REFRESH_TIMEOUT, keeping the last
    // value read, and is retried after FLAG_FAILURE_TTL.
    flag.refreshed().await;
    assert_eq!(
        flags.reads.load(Ordering::SeqCst),
        2,
        "one read for five calls"
    );
    assert_eq!(flag.refreshes.len(), 0);
    assert!(flag.refreshing.lock().unwrap().is_empty());
    assert!(flag.enabled(&alice).await);
    assert_eq!(flags.reads.load(Ordering::SeqCst), 2);
    tokio::time::advance(FLAG_FAILURE_TTL).await;
    let (answer, took) = timed(&flag, &alice).await;
    assert!(answer);
    assert_eq!(took, Duration::ZERO);
    assert_eq!(flag.refreshes.len(), 1);
}

/// A first read that opens a new connection to PostHog (a replica's first
/// reads after a deploy) took 380 ms to 1.1 s on dev and was cut off at
/// 300 ms: the person was off for `FLAG_FAILURE_TTL`, so their
/// `/agent-permissions` requests got the flag-off router's bare 404 and
/// Settings → Agents showed "Couldn't load these permissions".
#[tokio::test(start_paused = true)]
async fn a_first_read_on_a_new_posthog_connection_is_waited_for() {
    let (flags, flag) = counted(true);
    flags.delay_ms.store(1_200, Ordering::SeqCst);
    let alice = person("alice");

    let (answer, took) = timed(&flag, &alice).await;
    assert!(answer, "a slow first read still answers on");
    assert_eq!(took, Duration::from_millis(1_200));
    assert!(took < FLAG_READ_TIMEOUT);

    let (answer, took) = timed(&flag, &alice).await;
    assert!(answer);
    assert_eq!(took, Duration::ZERO, "the answer is cached");
    assert_eq!(flags.reads.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_never_read_person_waits_at_most_the_read_timeout_once() {
    let (flags, flag) = counted(true);
    flags.hang.store(true, Ordering::SeqCst);
    let alice = person("alice");

    let (answer, took) = timed(&flag, &alice).await;
    assert!(!answer, "a timed-out first read is off");
    assert!(took <= FLAG_READ_TIMEOUT, "waited {took:?}");

    let (answer, took) = timed(&flag, &alice).await;
    assert!(!answer);
    assert_eq!(took, Duration::ZERO, "the failure is cached");
    assert_eq!(flags.reads.load(Ordering::SeqCst), 1);

    // Past the failure TTL it still answers at once and refreshes behind.
    tokio::time::advance(FLAG_FAILURE_TTL).await;
    let (answer, took) = timed(&flag, &alice).await;
    assert!(!answer);
    assert_eq!(took, Duration::ZERO);
    assert_eq!(flag.refreshes.len(), 1);

    // The hanging refresh gives up; PostHog back: the next one picks the
    // value up.
    flag.refreshed().await;
    flags.hang.store(false, Ordering::SeqCst);
    tokio::time::advance(FLAG_FAILURE_TTL).await;
    assert!(!flag.enabled(&alice).await, "stale while it refreshes");
    flag.refreshed().await;
    assert!(flag.enabled(&alice).await);
}

#[tokio::test(start_paused = true)]
async fn a_flag_flip_is_picked_up_after_a_refresh() {
    let (flags, flag) = counted(true);
    let alice = person("alice");
    assert!(flag.enabled(&alice).await);

    flags.on.store(false, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL).await;
    assert!(flag.enabled(&alice).await, "stale while it refreshes");
    flag.refreshed().await;
    assert!(!flag.enabled(&alice).await, "turned off");

    flags.on.store(true, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL).await;
    assert!(!flag.enabled(&alice).await, "stale while it refreshes");
    flag.refreshed().await;
    assert!(flag.enabled(&alice).await, "turned back on");
    assert_eq!(flags.reads.load(Ordering::SeqCst), 3);
}

#[tokio::test(start_paused = true)]
async fn a_failed_read_with_no_value_read_is_off_and_cached() {
    let (flags, flag) = counted(true);
    flags.down.store(true, Ordering::SeqCst);
    let alice = person("alice");
    assert!(!flag.enabled(&alice).await);
    assert!(!flag.enabled(&alice).await);
    assert_eq!(flags.reads.load(Ordering::SeqCst), 1);
    tokio::time::advance(FLAG_FAILURE_TTL).await;
    assert!(!flag.enabled(&alice).await);
    flag.refreshed().await;
    assert_eq!(flags.reads.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn the_last_value_read_stands_through_an_outage_until_it_expires() {
    let (flags, flag) = counted(true);
    let alice = person("alice");
    assert!(flag.enabled(&alice).await);
    flags.down.store(true, Ordering::SeqCst);

    tokio::time::advance(FLAG_TTL).await;
    assert!(flag.enabled(&alice).await);
    flag.refreshed().await;
    assert!(
        flag.enabled(&alice).await,
        "a failed refresh keeps the last value"
    );

    tokio::time::advance(LAST_KNOWN_TTL - FLAG_TTL).await;
    assert!(
        !flag.enabled(&alice).await,
        "past the window an outage turns the flag off (the kill switch works), before any refresh"
    );
    flag.refreshed().await;
    assert!(!flag.enabled(&alice).await);

    // PostHog back: read afresh.
    flags.down.store(false, Ordering::SeqCst);
    tokio::time::advance(FLAG_FAILURE_TTL).await;
    flag.enabled(&alice).await;
    flag.refreshed().await;
    assert!(flag.enabled(&alice).await);
}

#[tokio::test(start_paused = true)]
async fn refreshes_in_flight_are_bounded() {
    let (flags, flag) = counted(false);
    let people: Vec<_> = (0..MAX_REFRESHES + 10)
        .map(|n| person(&format!("p{n}")))
        .collect();
    for user in &people {
        flag.enabled(user).await;
    }
    flags.hang.store(true, Ordering::SeqCst);
    tokio::time::advance(FLAG_TTL).await;
    for user in &people {
        let (answer, took) = timed(&flag, user).await;
        assert!(!answer);
        assert_eq!(took, Duration::ZERO);
    }
    assert_eq!(flag.refreshes.len(), MAX_REFRESHES);
    flag.refreshed().await;
    assert_eq!(flag.refreshes.len(), 0);
}

#[tokio::test]
async fn without_a_flag_client_it_is_off() {
    assert!(
        !PermissionsFlag::<Handle>::new(None)
            .enabled(&person("alice"))
            .await
    );
}

/// Answers only after `delay`, counting reads.
struct Slow {
    delay: Duration,
    reads: Arc<AtomicUsize>,
}

impl FeatureFlags for Slow {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        tokio::time::sleep(self.delay).await;
        Ok(FlagSnapshot::new([(
            AGENT_PERMISSIONS_FLAG.into(),
            FlagValue::Boolean(true),
        )]))
    }
}

#[tokio::test(start_paused = true)]
async fn callers_missing_together_share_one_read() {
    let reads = Arc::new(AtomicUsize::new(0));
    let flag = PermissionsFlag::new(Some(Slow {
        delay: Duration::from_millis(100),
        reads: Arc::clone(&reads),
    }));
    let alice = person("alice");
    let (a, b, c, d) = tokio::join!(
        flag.enabled(&alice),
        flag.enabled(&alice),
        flag.enabled(&alice),
        flag.enabled(&alice),
    );
    assert_eq!([a, b, c, d], [true; 4]);
    assert_eq!(reads.load(Ordering::SeqCst), 1);
    assert!(flag.reading.lock().unwrap().is_empty(), "no read lock left");
}
