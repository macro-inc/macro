use super::*;

#[tokio::test]
async fn counts_every_acquisition_of_any_connection() {
    let lock = MemRefreshLock::new();
    assert_eq!(lock.acquisitions(), 0);
    let one = lock.acquire(&ConnectionId("one".into())).await.unwrap();
    let two = lock.acquire(&ConnectionId("two".into())).await.unwrap();
    assert_eq!(lock.acquisitions(), 2);
    drop((one, two));
    let _again = lock.acquire(&ConnectionId("one".into())).await.unwrap();
    assert_eq!(lock.acquisitions(), 3);
}

#[tokio::test]
async fn a_waiter_is_counted_only_once_it_holds_the_lock() {
    let lock = Arc::new(MemRefreshLock::new());
    let id = ConnectionId("one".into());
    let held = lock.acquire(&id).await.unwrap();
    let waiter = tokio::spawn({
        let (lock, id) = (lock.clone(), id.clone());
        async move { drop(lock.acquire(&id).await) }
    });
    tokio::task::yield_now().await;
    assert_eq!(lock.acquisitions(), 1);
    drop(held);
    waiter.await.unwrap();
    assert_eq!(lock.acquisitions(), 2);
}
