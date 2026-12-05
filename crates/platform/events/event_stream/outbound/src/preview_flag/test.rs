use super::*;
use feature_flags_core::{FlagSnapshot, FlagValue};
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
    for slot in preview.cache.lock().unwrap().slots.values() {
        assert!(!slot.expired(Instant::now()));
        assert!(slot.expired(Instant::now() + FAILURE_TTL));
    }
    preview.cache.lock().unwrap().slots.clear();
    assert!(preview.enabled_for(&user).await);
    assert_eq!(flags.loads.load(Ordering::SeqCst), 2);
}

/// Past the threshold, a full cache of live entries is swept at most once per
/// [`FAILURE_TTL`]: the next new users insert without walking the map.
#[test]
fn a_full_cache_of_live_entries_is_swept_at_most_once_per_interval() {
    let preview = FeatureFlagPreview::new(Flags::default());
    {
        let mut cache = preview.cache.lock().unwrap();
        for index in 0..SWEEP_THRESHOLD {
            cache
                .slots
                .insert(format!("macro|user{index}@example.com"), Arc::default());
        }
    }

    preview.slot("macro|first@example.com");
    let first_sweep = preview.cache.lock().unwrap().last_sweep;
    assert!(first_sweep.is_some(), "the full cache is swept once");

    preview.slot("macro|second@example.com");
    let cache = preview.cache.lock().unwrap();
    assert_eq!(
        cache.last_sweep, first_sweep,
        "no second sweep within the interval"
    );
    assert_eq!(cache.slots.len(), SWEEP_THRESHOLD + 2);
}
