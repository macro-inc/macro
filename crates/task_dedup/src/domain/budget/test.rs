use std::time::Duration;

use super::JudgeBudget;

#[tokio::test(start_paused = true)]
async fn owner_budget_caps_and_refills() {
    let budget = JudgeBudget::new(10, 100);
    assert_eq!(budget.acquire("a", 8), 8);
    assert_eq!(budget.acquire("a", 8), 2);
    assert_eq!(budget.acquire("a", 1), 0);
    // Another owner has their own bucket.
    assert_eq!(budget.acquire("b", 4), 4);
    // Ten a minute: six seconds refills one call.
    tokio::time::advance(Duration::from_secs(6)).await;
    assert_eq!(budget.acquire("a", 5), 1);
}

#[tokio::test(start_paused = true)]
async fn global_budget_caps_all_owners() {
    let budget = JudgeBudget::new(10, 15);
    assert_eq!(budget.acquire("a", 10), 10);
    assert_eq!(budget.acquire("b", 10), 5);
    assert_eq!(budget.acquire("c", 1), 0);
}
