use super::*;

#[tokio::test]
async fn one_deadline_cancels_an_inflight_lookup_and_refuses_later_batches() {
    let budget = ProjectionBudget::new(Some(Uuid::nil()), Duration::from_millis(100));
    let result = budget
        .run(100, std::future::pending::<Result<(), DatabaseError>>())
        .await;
    assert!(result.is_err());
    assert!(budget.exceeded.load(Ordering::Relaxed));
    let later: Result<(), DatabaseError> = budget
        .run(100, async {
            panic!("expired request must not start another lookup")
        })
        .await;
    assert!(later.is_err());
    assert_eq!(budget.batches.load(Ordering::Relaxed), 1);
    assert_eq!(budget.companies.load(Ordering::Relaxed), 0);
}

#[tokio::test(start_paused = true)]
async fn only_time_inside_lookups_spends_the_budget() {
    let budget = ProjectionBudget::new(Some(Uuid::nil()), Duration::from_secs(15));
    let lookup = || async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        Ok::<_, DatabaseError>(())
    };
    // The schema and cell reads around the lookups are not activity work.
    tokio::time::advance(Duration::from_secs(20)).await;
    budget
        .run(1, lookup())
        .await
        .expect("a ten-second lookup fits the budget");
    tokio::time::advance(Duration::from_secs(20)).await;
    budget.check().expect("time between lookups is not spent");
    let overrun = Instant::now();
    assert!(budget.run(1, lookup()).await.is_err());
    assert_eq!(overrun.elapsed(), Duration::from_secs(5));
    assert!(budget.exceeded.load(Ordering::Relaxed));
    assert_eq!(budget.companies.load(Ordering::Relaxed), 1);
}
