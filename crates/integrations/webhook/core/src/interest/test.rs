use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default)]
struct Probe {
    calls: AtomicUsize,
    fail: AtomicBool,
}

impl WebhookInterest for &'static Probe {
    type Err = anyhow::Error;

    async fn any_webhook_names(&self, event_name: &str) -> Result<bool, Self::Err> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fail.load(Ordering::SeqCst) {
            anyhow::bail!("database down");
        }
        Ok(event_name == "document.updated")
    }
}

fn probe() -> &'static Probe {
    Box::leak(Box::default())
}

/// One probe per event name per interval, whatever the answer.
#[tokio::test]
async fn answers_are_reused_per_event_name() {
    let inner = probe();
    let cached = CachedInterest::new(inner);

    assert!(cached.any_webhook_names("document.updated").await.unwrap());
    assert!(cached.any_webhook_names("document.updated").await.unwrap());
    assert!(!cached.any_webhook_names("email.labeled").await.unwrap());
    assert!(!cached.any_webhook_names("email.labeled").await.unwrap());

    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
}

/// A failed probe is not cached: the next event asks again.
#[tokio::test]
async fn a_failed_probe_is_asked_again() {
    let inner = probe();
    inner.fail.store(true, Ordering::SeqCst);
    let cached = CachedInterest::new(inner);

    assert!(cached.any_webhook_names("document.updated").await.is_err());
    inner.fail.store(false, Ordering::SeqCst);
    assert!(cached.any_webhook_names("document.updated").await.unwrap());

    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
}

/// An answer older than the interval is probed again.
#[tokio::test]
async fn an_expired_answer_is_probed_again() {
    let inner = probe();
    let cached = CachedInterest::new(inner);
    assert!(cached.any_webhook_names("document.updated").await.unwrap());

    for (_, at) in cached.answers.lock().unwrap().values_mut() {
        *at -= INTEREST_TTL;
    }
    assert!(cached.any_webhook_names("document.updated").await.unwrap());

    assert_eq!(inner.calls.load(Ordering::SeqCst), 2);
}
