use super::*;
use feature_flags::{FlagSnapshot, FlagValue};
use rootcause::Report;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Clone, Default)]
struct Flags {
    loads: Arc<AtomicUsize>,
    fail: Arc<AtomicBool>,
    /// Signalled when a load starts.
    started: Arc<tokio::sync::Notify>,
    /// Holds a load until signalled, when `wait` is set.
    gate: Arc<tokio::sync::Notify>,
    wait: Arc<AtomicBool>,
}

impl FeatureFlags for Flags {
    async fn load(&self, _user: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        self.started.notify_one();
        if self.wait.load(Ordering::SeqCst) {
            self.gate.notified().await;
        }
        if self.fail.load(Ordering::SeqCst) {
            return Err(rootcause::report!("flag service down"));
        }
        Ok(FlagSnapshot::new([(
            PUBLIC_EVENT_STREAM_FLAG.to_owned(),
            FlagValue::Boolean(true),
        )]))
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|reader@example.com".to_owned()).unwrap()
}

/// Concurrent evaluations for one user share a single flag load: the
/// second arrives while the first is still loading.
#[tokio::test]
async fn concurrent_evaluations_share_one_load() {
    let flags = Flags::default();
    flags.wait.store(true, Ordering::SeqCst);
    let preview = FeatureFlagPreview::new(flags.clone());
    let user = user();

    let release = async {
        flags.started.notified().await;
        flags.gate.notify_one();
    };
    let (first, second, ()) = tokio::join!(
        preview.enabled_for(&user),
        preview.enabled_for(&user),
        release
    );

    assert!(first);
    assert!(second);
    assert_eq!(flags.loads.load(Ordering::SeqCst), 1);
}

/// A failed evaluation reads off and is reused briefly, so an outage does
/// not cost a load per event; once it expires the flag is loaded again.
#[tokio::test]
async fn a_failed_evaluation_is_cached_briefly_as_off() {
    let flags = Flags::default();
    flags.fail.store(true, Ordering::SeqCst);
    let preview = FeatureFlagPreview::new(flags.clone());
    let user = user();

    assert!(!preview.enabled_for(&user).await);
    assert!(!preview.enabled_for(&user).await);
    assert_eq!(flags.loads.load(Ordering::SeqCst), 1);

    flags.fail.store(false, Ordering::SeqCst);
    // Expire the failure without waiting for it.
    for slot in preview.cache.lock().unwrap().values() {
        assert!(!slot.expired(Instant::now()));
        assert!(slot.expired(Instant::now() + FAILURE_TTL));
    }
    preview.cache.lock().unwrap().clear();
    assert!(preview.enabled_for(&user).await);
    assert_eq!(flags.loads.load(Ordering::SeqCst), 2);
}
