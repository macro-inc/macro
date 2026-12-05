use super::*;
use macro_user_id::user_id::MacroUserIdStr;
use rate_limit_core::RateLimitExceeded;
use rootcause::Report;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Counters held in memory, as Redis holds them: a spend adds its whole cost
/// or nothing. `down` makes every spend fail, as Redis being unreachable does.
#[derive(Clone, Default)]
struct Counters {
    counts: Arc<Mutex<HashMap<Vec<u8>, u64>>>,
    down: Arc<Mutex<bool>>,
    /// Every spend takes this long.
    delay: Duration,
    /// Spends asked of the store, answered or not.
    calls: Arc<Mutex<u32>>,
    /// Notified after every spend the store answered.
    answered: Arc<tokio::sync::Notify>,
}

impl RateBudgetPort for Counters {
    async fn spend(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
        cost: u64,
    ) -> Result<Result<u64, RateLimitExceeded>, Report> {
        *self.calls.lock().unwrap() += 1;
        tokio::time::sleep(self.delay).await;
        if *self.down.lock().unwrap() {
            return Err(rootcause::report!("redis unavailable"));
        }
        let spent = {
            let mut counts = self.counts.lock().unwrap();
            let count = counts.entry(key.as_bytes().to_vec()).or_default();
            if *count + cost > config.max_count {
                Err(RateLimitExceeded {
                    current_count: *count,
                    max_count: config.max_count,
                    retry_after: config.window,
                })
            } else {
                *count += cost;
                Ok(*count)
            }
        };
        self.answered.notify_one();
        Ok(spent)
    }
}

impl Counters {
    /// The page time `user` spent, in milliseconds.
    fn page_ms(&self, user: &str) -> u64 {
        self.count(&page_time_key(user))
    }

    /// The starts `user` spent this minute.
    fn starts(&self, user: &str) -> u64 {
        self.count(&starts_key(user))
    }

    fn count(&self, key: &RateLimitKey) -> u64 {
        self.counts
            .lock()
            .unwrap()
            .get(key.as_bytes())
            .copied()
            .unwrap_or(0)
    }
}

const USER: &str = "user@example.com";
const MACRO_USER: &str = "macro|user@example.com";

fn stream_budget(counters: &Counters, admission: Admission) -> StreamBudget<Counters> {
    StreamBudget::new(
        SyncStreamBudget::new(counters.clone()),
        MacroUserIdStr::try_from(MACRO_USER.to_owned()).unwrap(),
        admission,
    )
}

#[tokio::test]
async fn a_user_may_start_a_limited_number_of_streams_a_minute() {
    let budget = SyncStreamBudget::new(Counters::default());
    for _ in 0..STARTS_PER_MINUTE {
        assert_eq!(budget.admit(USER).await, Admission::Admitted);
    }
    assert_eq!(
        budget.admit(USER).await,
        Admission::Refused {
            retry_after: Duration::from_secs(60)
        }
    );
    // Another user's budget is their own.
    assert_eq!(budget.admit("other@example.com").await, Admission::Admitted);
}

#[tokio::test]
async fn a_page_past_the_hours_page_time_ends_the_stream_and_refuses_the_next() {
    let budget = SyncStreamBudget::new(Counters::default());
    assert_eq!(budget.admit(USER).await, Admission::Admitted);
    assert_eq!(
        budget.charge(USER, Duration::from_secs(29 * 60)).await,
        Charge::Charged
    );
    // Two minutes do not fit in the minute left: the stream ends.
    assert_eq!(
        budget.charge(USER, Duration::from_secs(2 * 60)).await,
        Charge::Spent
    );
    // The page took what was left, so no stream starts until the hour ends.
    assert_eq!(
        budget.admit(USER).await,
        Admission::Refused {
            retry_after: Duration::from_secs(60 * 60)
        }
    );
}

#[tokio::test]
async fn a_start_refused_for_page_time_spends_no_start() {
    let counters = Counters::default();
    let budget = SyncStreamBudget::new(counters.clone());
    assert_eq!(budget.admit(USER).await, Admission::Admitted);
    assert_eq!(
        budget
            .charge(USER, Duration::from_millis(PAGE_MS_PER_HOUR))
            .await,
        Charge::Spent
    );

    for _ in 0..=STARTS_PER_MINUTE {
        assert_eq!(
            budget.admit(USER).await,
            Admission::Refused {
                retry_after: Duration::from_secs(60 * 60)
            }
        );
    }

    // Only the stream that ran counted a start.
    assert_eq!(counters.starts(USER), 1);
}

#[tokio::test]
async fn streams_run_when_the_budget_cannot_be_read() {
    let counters = Counters::default();
    *counters.down.lock().unwrap() = true;
    let budget = SyncStreamBudget::new(counters);
    for _ in 0..=STARTS_PER_MINUTE {
        assert_eq!(budget.admit(USER).await, Admission::Unavailable);
    }
    assert_eq!(
        budget.charge(USER, Duration::from_secs(60 * 60)).await,
        Charge::Unavailable
    );
}

#[tokio::test(start_paused = true)]
async fn a_slow_store_lets_the_stream_run_without_holding_it() {
    let budget = SyncStreamBudget::new(Counters {
        delay: Duration::from_secs(5),
        ..Counters::default()
    });
    let started = tokio::time::Instant::now();
    assert_eq!(budget.admit(USER).await, Admission::Unavailable);
    assert_eq!(
        budget.charge(USER, Duration::from_secs(1)).await,
        Charge::Unavailable
    );
    // Each answer waits at most `STORE_TIMEOUT`.
    assert!(started.elapsed() <= STORE_TIMEOUT * 2);
}

#[tokio::test]
async fn a_start_spends_almost_none_of_the_page_time() {
    let budget = SyncStreamBudget::new(Counters::default());
    for _ in 0..STARTS_PER_MINUTE {
        assert_eq!(budget.admit(USER).await, Admission::Admitted);
    }
    // The minute's starts leave the hour's page time whole but for 1 ms each.
    assert_eq!(
        budget
            .charge(
                USER,
                Duration::from_millis(PAGE_MS_PER_HOUR - STARTS_PER_MINUTE * PAGE_MS_TO_START)
            )
            .await,
        Charge::Charged
    );
}

#[tokio::test(start_paused = true)]
async fn a_turn_handed_back_charges_its_page_once() {
    let counters = Counters::default();
    let stream = stream_budget(&counters, Admission::Admitted);
    let turn = stream.turn(());
    tokio::time::advance(Duration::from_secs(3)).await;

    assert_eq!(stream.charge(turn).await, PageCharge::Charged);

    assert_eq!(counters.page_ms(MACRO_USER), 3_000);
    // Handing the turn back took its charge: dropping it charged nothing.
    assert_eq!(*counters.calls.lock().unwrap(), 1);
    assert_eq!(
        tokio::runtime::Handle::current()
            .metrics()
            .num_alive_tasks(),
        0
    );
}

#[tokio::test(start_paused = true)]
async fn a_turn_dropped_mid_page_charges_its_page_once() {
    let counters = Counters::default();
    let stream = stream_budget(&counters, Admission::Admitted);
    let turn = stream.turn(());
    tokio::time::advance(Duration::from_secs(2)).await;

    // The stream was dropped while the page ran, which still cost its time.
    drop(turn);
    counters.answered.notified().await;

    assert_eq!(counters.page_ms(MACRO_USER), 2_000);
    assert_eq!(*counters.calls.lock().unwrap(), 1);
}

#[tokio::test]
async fn a_stream_stops_asking_the_store_once_it_did_not_answer() {
    let counters = Counters::default();
    *counters.down.lock().unwrap() = true;
    let stream = stream_budget(&counters, Admission::Admitted);

    for _ in 0..3 {
        assert_eq!(
            stream.charge(stream.turn(())).await,
            PageCharge::Unavailable
        );
    }
    assert_eq!(*counters.calls.lock().unwrap(), 1);

    // A stream admitted without an answer never asks.
    let unadmitted = stream_budget(&counters, Admission::Unavailable);
    assert_eq!(
        unadmitted.charge(unadmitted.turn(())).await,
        PageCharge::Unavailable
    );
    assert_eq!(*counters.calls.lock().unwrap(), 1);
}
