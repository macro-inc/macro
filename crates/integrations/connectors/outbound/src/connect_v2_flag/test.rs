use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

/// Answers every load with `answer`, counting the loads.
struct CountingFlags {
    answer: Result<bool, String>,
    loads: AtomicUsize,
}

impl CountingFlags {
    fn new(answer: Result<bool, String>) -> Self {
        Self {
            answer,
            loads: AtomicUsize::new(0),
        }
    }
}

impl FeatureFlags for CountingFlags {
    async fn load(&self, _user: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        match &self.answer {
            Ok(on) => Ok(FlagSnapshot::new([(
                CONNECT_V2_FLAG_KEY.to_owned(),
                FlagValue::Boolean(*on),
            )])),
            Err(message) => Err(rootcause::report!("{message}")),
        }
    }
}

fn loads(flag: &CachedConnectV2Flag<CountingFlags>) -> usize {
    flag.flags.as_ref().unwrap().loads.load(Ordering::SeqCst)
}

#[tokio::test]
async fn reads_the_flag_once_per_user_within_the_cache_window() {
    let flag = CachedConnectV2Flag::new(Some(CountingFlags::new(Ok(true))));

    assert!(flag.read(&user()).await.unwrap());
    assert!(flag.read(&user()).await.unwrap());
    assert_eq!(loads(&flag), 1);
}

#[tokio::test]
async fn a_failed_read_is_an_error_and_is_not_cached() {
    let flag = CachedConnectV2Flag::new(Some(CountingFlags::new(Err("down".to_owned()))));

    assert!(flag.read(&user()).await.is_err());
    assert!(flag.read(&user()).await.is_err());
    assert_eq!(loads(&flag), 2);
}

#[tokio::test]
async fn the_flag_off_reads_off() {
    let flag = CachedConnectV2Flag::new(Some(CountingFlags::new(Ok(false))));

    assert!(!flag.read(&user()).await.unwrap());
}

#[tokio::test]
async fn without_a_flag_provider_nobody_is_flagged() {
    let flag = CachedConnectV2Flag::<CountingFlags>::new(None);

    assert!(!flag.read(&user()).await.unwrap());
}

#[tokio::test]
async fn a_local_stack_puts_everyone_on_without_reading_the_provider() {
    let flag = CachedConnectV2Flag::new(Some(CountingFlags::new(Ok(false)))).everyone_on(true);

    assert!(flag.read(&user()).await.unwrap());
    assert_eq!(loads(&flag), 0);
}
