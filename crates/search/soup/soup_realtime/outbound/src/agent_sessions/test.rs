use std::sync::atomic::{AtomicUsize, Ordering};

use soup_realtime_core::models::Delivery;

use super::*;

struct FlakyDelivery {
    attempts: AtomicUsize,
    expected: SoupRealtimePatch,
}

impl SoupRealtimeService for FlakyDelivery {
    async fn notify_users(&self, patches: Vec<SoupRealtimePatch>) -> Result<Delivery, Report> {
        assert_eq!(patches.as_slice(), std::slice::from_ref(&self.expected));
        if self.attempts.fetch_add(1, Ordering::Relaxed) < 2 {
            return Err(rootcause::report!("transient delivery failure"));
        }
        Ok(Delivery::default())
    }
}

#[tokio::test(start_paused = true)]
async fn session_signal_retries_the_same_update_after_transient_failures() {
    let session = AgentSessionId::new();
    let delivery = Arc::new(FlakyDelivery {
        attempts: AtomicUsize::new(0),
        expected: SoupRealtimePatch::for_entity(Patch::Updated(
            EntityType::AgentSession.with_entity_string(session.to_string()),
        )),
    });

    SoupSessionListSignal(delivery.clone())
        .session_changed(session)
        .await
        .unwrap();

    assert_eq!(delivery.attempts.load(Ordering::Relaxed), 3);
}
