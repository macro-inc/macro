//! The `RefreshLock` contract.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use connector_core::model::ConnectionId;
use connector_core::ports::outbound::RefreshLock;
use futures::future::join_all;
use tokio::sync::oneshot;
use tokio::sync::oneshot::error::TryRecvError;

use super::support::PATIENCE;

/// Tasks in the `counted` case.
const TASKS: usize = 8;
/// Acquisitions per task in the `counted` case.
const ROUNDS: usize = 25;
/// How often a holder yields while holding, so a broken lock lets others in.
const YIELDS: usize = 4;

/// One holder per connection at a time across concurrent tasks; dropping the
/// guard lets the next in; different connections don't block each other.
///
/// In detail, case by case (each panics as `refresh_lock/<case>`):
///
/// - `exclusive`: while one task holds a connection's lock, another task's
///   `acquire` of it waits; dropping the guard lets it in.
/// - `counted`: many tasks acquiring one connection, holding it across
///   yields, never overlap, and every acquisition completes.
/// - `independent`: holding one connection's lock doesn't block another's.
/// - `reacquire`: a dropped guard frees the lock for the same task.
/// - `dropped_elsewhere`: a guard dropped on another task frees the lock.
///
/// Waits that a working lock always finishes give up after a generous
/// timeout and panic; run the suite on a paused tokio clock
/// (`start_paused = true`) and they fail at once when nothing else can run.
pub async fn refresh_lock<L: RefreshLock + 'static>(lock: Arc<L>) {
    exclusive(lock.clone()).await;
    counted(lock.clone()).await;
    independent(lock.as_ref()).await;
    reacquire(lock.as_ref()).await;
    dropped_elsewhere(lock.as_ref()).await;
}

/// `fut`'s output, or a panic naming `case` and `what` if it doesn't finish in time.
async fn within<T>(case: &str, what: &str, fut: impl Future<Output = T>) -> T {
    tokio::time::timeout(PATIENCE, fut)
        .await
        .unwrap_or_else(|_| panic!("refresh_lock/{case}: {what} never happened"))
}

async fn acquired<L: RefreshLock + ?Sized>(
    lock: &L,
    case: &str,
    what: &str,
    id: &ConnectionId,
) -> Box<dyn Send> {
    within(case, what, lock.acquire(id))
        .await
        .unwrap_or_else(|e| panic!("refresh_lock/{case}: acquire({}) failed: {e}", id.0))
}

async fn yield_a_few() {
    for _ in 0..YIELDS {
        tokio::task::yield_now().await;
    }
}

async fn exclusive<L: RefreshLock + 'static>(lock: Arc<L>) {
    const CASE: &str = "exclusive";
    let id = ConnectionId("conn_lock_exclusive".into());
    let held = acquired(lock.as_ref(), CASE, "the first acquire", &id).await;

    let (started_tx, started_rx) = oneshot::channel();
    let (got_tx, mut got_rx) = oneshot::channel();
    let second = tokio::spawn({
        let (lock, id) = (lock.clone(), id.clone());
        async move {
            let _ = started_tx.send(());
            let guard = lock.acquire(&id).await;
            let _ = got_tx.send(());
            drop(guard);
        }
    });
    within(CASE, "the second task starting", started_rx)
        .await
        .unwrap_or_else(|_| panic!("refresh_lock/{CASE}: the second task died"));
    // Let the second task run into `acquire` and, on a broken lock, past it.
    yield_a_few().await;
    assert!(
        matches!(got_rx.try_recv(), Err(TryRecvError::Empty)),
        "refresh_lock/{CASE}: a second task acquired a connection's lock while the first \
         still held it"
    );

    drop(held);
    within(
        CASE,
        "the waiting task acquiring after the guard dropped",
        got_rx,
    )
    .await
    .unwrap_or_else(|_| panic!("refresh_lock/{CASE}: the waiting task died"));
    within(CASE, "the second task finishing", second)
        .await
        .unwrap_or_else(|e| panic!("refresh_lock/{CASE}: the second task failed: {e}"));
}

async fn counted<L: RefreshLock + 'static>(lock: Arc<L>) {
    const CASE: &str = "counted";
    let id = ConnectionId("conn_lock_counted".into());
    let inside = Arc::new(AtomicUsize::new(0));
    let overlaps = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));

    let tasks = (0..TASKS).map(|_| {
        let (lock, id) = (lock.clone(), id.clone());
        let (inside, overlaps, done) = (inside.clone(), overlaps.clone(), done.clone());
        tokio::spawn(async move {
            for _ in 0..ROUNDS {
                let guard = lock
                    .acquire(&id)
                    .await
                    .unwrap_or_else(|e| panic!("refresh_lock/{CASE}: acquire failed: {e}"));
                if inside.fetch_add(1, Ordering::SeqCst) != 0 {
                    overlaps.fetch_add(1, Ordering::SeqCst);
                }
                yield_a_few().await;
                inside.fetch_sub(1, Ordering::SeqCst);
                drop(guard);
                done.fetch_add(1, Ordering::SeqCst);
            }
        })
    });
    let results = within(CASE, "every task finishing its rounds", join_all(tasks)).await;
    for result in results {
        result.unwrap_or_else(|e| panic!("refresh_lock/{CASE}: a task failed: {e}"));
    }
    assert_eq!(
        overlaps.load(Ordering::SeqCst),
        0,
        "refresh_lock/{CASE}: tasks held one connection's lock at the same time"
    );
    assert_eq!(
        done.load(Ordering::SeqCst),
        TASKS * ROUNDS,
        "refresh_lock/{CASE}: not every acquisition completed"
    );
}

async fn independent<L: RefreshLock + ?Sized>(lock: &L) {
    const CASE: &str = "independent";
    let (one, two) = (
        ConnectionId("conn_lock_independent_1".into()),
        ConnectionId("conn_lock_independent_2".into()),
    );
    let held = acquired(lock, CASE, "acquiring connection 1", &one).await;
    let other = acquired(
        lock,
        CASE,
        "acquiring connection 2 while connection 1 is held",
        &two,
    )
    .await;
    drop(other);
    let again = acquired(
        lock,
        CASE,
        "acquiring connection 2 again while connection 1 is held",
        &two,
    )
    .await;
    drop((held, again));
}

async fn reacquire<L: RefreshLock + ?Sized>(lock: &L) {
    const CASE: &str = "reacquire";
    let id = ConnectionId("conn_lock_reacquire".into());
    for round in 0..3 {
        let guard = acquired(
            lock,
            CASE,
            &format!("acquire number {} after dropping the guard", round + 1),
            &id,
        )
        .await;
        drop(guard);
    }
}

async fn dropped_elsewhere<L: RefreshLock + ?Sized>(lock: &L) {
    const CASE: &str = "dropped_elsewhere";
    let id = ConnectionId("conn_lock_elsewhere".into());
    let guard = acquired(lock, CASE, "the first acquire", &id).await;
    within(
        CASE,
        "dropping the guard on another task",
        tokio::spawn(async move { drop(guard) }),
    )
    .await
    .unwrap_or_else(|e| panic!("refresh_lock/{CASE}: the dropping task failed: {e}"));
    let again = acquired(
        lock,
        CASE,
        "acquiring after the guard was dropped on another task",
        &id,
    )
    .await;
    drop(again);
}
