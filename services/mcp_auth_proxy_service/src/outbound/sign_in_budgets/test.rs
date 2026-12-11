use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr},
    sync::Mutex,
    time::Duration,
};

use rate_limit_core::{
    RateLimitCheckResult, RateLimitConfig, RateLimitExceeded, RateLimitKey, RateLimitPort,
    RateLimitServiceImpl,
};
use rootcause::Report;

use super::RateLimitedSignInBudgets;
use crate::domain::{
    ports::SignInBudgets,
    sign_in_budgets::{
        CallerNetwork, SignInBudget, SignInBudgetLimit, SignInBudgetOutcome, SignInBudgetScope,
        code_request_budgets,
    },
};

/// Fixed-window counters in memory, one per key, that can be told to fail.
#[derive(Default)]
struct FakeCounters {
    counts: Mutex<HashMap<Vec<u8>, u64>>,
    fail_after_checks: Mutex<Option<usize>>,
}

impl FakeCounters {
    fn total(&self) -> u64 {
        self.counts.lock().expect("counts lock").values().sum()
    }

    fn fail_after(&self, checks: usize) {
        *self.fail_after_checks.lock().expect("fail lock") = Some(checks);
    }
}

impl RateLimitPort for FakeCounters {
    async fn check(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitCheckResult, Report> {
        if let Some(remaining) = self.fail_after_checks.lock().expect("fail lock").as_mut() {
            if *remaining == 0 {
                return Err(rootcause::report!("counter store unreachable"));
            }
            *remaining -= 1;
        }
        let mut counts = self.counts.lock().expect("counts lock");
        let count = counts.entry(key.as_bytes().to_vec()).or_default();
        if *count >= config.max_count {
            return Ok(Err(RateLimitExceeded {
                current_count: *count,
                max_count: config.max_count,
                retry_after: config.window,
            }));
        }
        *count += 1;
        Ok(Ok(*count))
    }

    async fn decrement(&self, key: &RateLimitKey) -> Result<(), Report> {
        let mut counts = self.counts.lock().expect("counts lock");
        if let Some(count) = counts.get_mut(key.as_bytes()) {
            *count = count.saturating_sub(1);
        }
        Ok(())
    }
}

fn budgets() -> RateLimitedSignInBudgets<RateLimitServiceImpl<FakeCounters>> {
    RateLimitedSignInBudgets::new(RateLimitServiceImpl {
        repo: FakeCounters::default(),
    })
}

fn caller() -> CallerNetwork {
    CallerNetwork::of(Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7))))
}

fn network_budget(max: u16, window: Duration) -> SignInBudget {
    SignInBudget {
        scope: SignInBudgetScope::Network(caller()),
        limit: SignInBudgetLimit { max, window },
    }
}

#[tokio::test]
async fn a_request_spends_from_every_budget() {
    let budgets = budgets();

    let outcome = budgets
        .spend(&code_request_budgets(caller(), "session-1"))
        .await
        .expect("counted");

    assert_eq!(outcome, SignInBudgetOutcome::Spent);
    assert_eq!(budgets.limiter.repo.total(), 3);
}

/// One scope's budgets of different windows are separate counters.
#[tokio::test]
async fn budgets_of_one_scope_and_different_windows_count_apart() {
    let budgets = budgets();
    let short = network_budget(1, Duration::from_secs(60));
    let long = network_budget(2, Duration::from_secs(3600));

    let first = budgets
        .spend(std::slice::from_ref(&long))
        .await
        .expect("counted");
    let second = budgets
        .spend(std::slice::from_ref(&short))
        .await
        .expect("counted");

    assert_eq!(first, SignInBudgetOutcome::Spent);
    assert_eq!(second, SignInBudgetOutcome::Spent);
}

#[tokio::test]
async fn an_exhausted_budget_gives_back_what_the_request_took() {
    let budgets = budgets();
    let roomy = network_budget(10, Duration::from_secs(3600));
    let tight = SignInBudget {
        scope: SignInBudgetScope::Session("session-1".to_owned()),
        limit: SignInBudgetLimit {
            max: 1,
            window: Duration::from_secs(600),
        },
    };
    let request = [roomy, tight];
    budgets.spend(&request).await.expect("counted");

    let outcome = budgets.spend(&request).await.expect("counted");

    assert_eq!(outcome, SignInBudgetOutcome::Exhausted);
    assert_eq!(
        budgets.limiter.repo.total(),
        2,
        "only the first request counts"
    );
}

#[tokio::test]
async fn a_failed_count_gives_back_what_the_request_took() {
    let budgets = budgets();
    budgets.limiter.repo.fail_after(2);

    let result = budgets
        .spend(&code_request_budgets(caller(), "session-1"))
        .await;

    assert!(result.is_err());
    assert_eq!(budgets.limiter.repo.total(), 0);
}
