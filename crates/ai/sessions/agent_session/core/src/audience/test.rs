use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;

#[tokio::test]
async fn session_audience_checks_authorization_with_bounded_concurrency() {
    let candidates: HashSet<_> = (0..32)
        .map(|i| format!("macro|viewer{i}@example.com"))
        .collect();
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let (active, peak) = (&active, &peak);
    let viewers = authorize_viewers(candidates, |user| async move {
        let count = active.fetch_add(1, Ordering::Relaxed) + 1;
        peak.fetch_max(count, Ordering::Relaxed);
        tokio::task::yield_now().await;
        active.fetch_sub(1, Ordering::Relaxed);
        if user.as_ref() == "macro|viewer0@example.com" {
            Err(AccessError::Unauthorized)
        } else {
            Ok(())
        }
    })
    .await
    .unwrap();

    assert_eq!(viewers.len(), 31);
    assert_eq!(peak.load(Ordering::Relaxed), 8);
}
