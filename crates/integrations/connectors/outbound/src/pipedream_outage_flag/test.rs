use super::*;
use feature_flags_core::{FlagSnapshot, FlagValue};
use std::sync::atomic::{AtomicUsize, Ordering};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

/// Answers every load with `answer`, counting the loads.
struct CountingFlags {
    answer: Result<bool, String>,
    loads: AtomicUsize,
}

impl FeatureFlags for CountingFlags {
    async fn load(&self, _user: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        match &self.answer {
            Ok(on) => Ok(FlagSnapshot::new([(
                PIPEDREAM_OUTAGE_FLAG_KEY.into(),
                FlagValue::Boolean(*on),
            )])),
            Err(message) => Err(rootcause::report!("{message}")),
        }
    }
}

fn flag(answer: Result<bool, String>) -> CachedPipedreamOutageFlag<CountingFlags> {
    CachedPipedreamOutageFlag::new(
        Some(CountingFlags {
            answer,
            loads: AtomicUsize::new(0),
        }),
        FlagRefresh::default(),
    )
}

fn loads(flag: &CachedPipedreamOutageFlag<CountingFlags>) -> usize {
    flag.flags.as_ref().unwrap().loads.load(Ordering::SeqCst)
}

#[tokio::test]
async fn reads_the_flag_once_per_user_within_the_cache_window() {
    let flag = flag(Ok(true));

    assert!(flag.in_outage(&user()).await);
    assert!(flag.in_outage(&user()).await);
    assert_eq!(loads(&flag), 1);
}

#[tokio::test]
async fn a_failed_read_is_off_and_is_not_cached() {
    let flag = flag(Err("down".to_owned()));

    assert!(!flag.in_outage(&user()).await);
    assert!(!flag.in_outage(&user()).await);
    assert_eq!(loads(&flag), 2);
}

#[tokio::test]
async fn without_a_flag_provider_the_switch_is_off() {
    let flag = CachedPipedreamOutageFlag::<CountingFlags>::new(None, FlagRefresh::default());

    assert!(!flag.in_outage(&user()).await);
}
