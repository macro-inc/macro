use std::time::Duration;

use super::JudgeBudget;

#[tokio::test(start_paused = true)]
async fn owner_budget_caps_and_refills() {
    let budget = JudgeBudget::new(10, 100, 0, 0);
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
    let budget = JudgeBudget::new(10, 15, 0, 0);
    assert_eq!(budget.acquire("a", 10), 10);
    assert_eq!(budget.acquire("b", 10), 5);
    assert_eq!(budget.acquire("c", 1), 0);
}

#[tokio::test(start_paused = true)]
async fn heavy_owners_cannot_take_a_light_owners_reserve() {
    // Production shape: 60 per owner, 300 overall with 40 held back for an
    // owner's first 10 calls in the window.
    let budget = JudgeBudget::new(60, 300, 40, 10);
    for owner in ["a", "b", "c", "d", "e"] {
        budget.acquire(owner, 60);
    }
    // The shared part is spent; heavy owners get nothing more.
    assert_eq!(budget.acquire("a", 10), 0);

    // A light owner still gets its first create's worth.
    assert_eq!(budget.acquire("f", 10), 10);
    // Past its light allowance it waits for the shared part like everyone.
    assert_eq!(budget.acquire("f", 10), 0);
    // The reserve serves a few more light owners, never more than its size.
    let light = ["g", "h", "i", "j", "k"]
        .into_iter()
        .map(|owner| budget.acquire(owner, 10))
        .sum::<usize>();
    assert_eq!(light, 30);
}

#[tokio::test(start_paused = true)]
async fn owners_denied_by_the_shared_budget_stay_heavy() {
    let budget = JudgeBudget::new(60, 300, 40, 10);
    // Six owners keep asking for a create's worth every two seconds for three
    // minutes: 300 calls a minute each, far past the shared 260. The shared
    // bucket denies most of it, so their own buckets stay nearly full.
    let heavy = ["a", "b", "c", "d", "e", "g"];
    for _ in 0..90 {
        for owner in heavy {
            budget.acquire(owner, 10);
        }
        tokio::time::advance(Duration::from_secs(2)).await;
    }
    // Still asking, they never get the reserve...
    for owner in heavy {
        budget.acquire(owner, 10);
    }
    assert_eq!(budget.acquire("a", 10), 0);
    // ...so it is all there for a newcomer's first create.
    assert_eq!(budget.acquire("f", 10), 10);
}
