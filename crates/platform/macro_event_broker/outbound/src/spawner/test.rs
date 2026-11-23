use super::*;

#[tokio::test]
async fn tracked_publish_remains_owned_by_the_original_tracker() {
    let tracker = TaskTracker::new();
    let spawner = TrackedSpawner::new(tracker.clone());
    let handle = spawner.clone().spawn(std::future::pending::<()>());

    tracker.close();
    assert!(!tracker.is_empty());

    handle.abort();
    assert!(handle.await.unwrap_err().is_cancelled());
    tracker.wait().await;
    assert!(tracker.is_empty());
}
