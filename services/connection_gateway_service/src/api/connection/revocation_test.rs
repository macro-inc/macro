//! A manager's socket closes once its grant is revoked.
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;

use super::until_revoked;

/// The watcher keeps the socket open while the key authenticates or the
/// check fails, and resolves at the first check after the grant is revoked.
#[tokio::test(start_paused = true)]
async fn a_socket_closes_at_the_first_check_after_revocation() {
    let interval = Duration::from_secs(60);
    let revoked = Arc::new(AtomicBool::new(false));
    let checks = Arc::new(AtomicUsize::new(0));
    let watcher = tokio::spawn({
        let revoked = revoked.clone();
        let checks = checks.clone();
        until_revoked(
            move || {
                let n = checks.fetch_add(1, Ordering::SeqCst);
                let revoked = revoked.load(Ordering::SeqCst);
                // The second check fails outright: the socket stays open.
                async move { if n == 1 { None } else { Some(!revoked) } }
            },
            interval,
        )
    });

    tokio::time::sleep(interval * 3 + Duration::from_secs(1)).await;
    assert!(!watcher.is_finished());
    assert_eq!(checks.load(Ordering::SeqCst), 3);

    revoked.store(true, Ordering::SeqCst);
    tokio::time::sleep(interval).await;
    tokio::task::yield_now().await;
    assert!(watcher.is_finished());
    assert_eq!(checks.load(Ordering::SeqCst), 4);
}
