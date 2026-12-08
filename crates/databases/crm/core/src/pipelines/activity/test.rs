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
