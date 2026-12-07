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
                CONNECTOR_SERVICE_FLAG_KEY.to_owned(),
                FlagValue::Boolean(*on),
            )])),
            Err(message) => Err(rootcause::report!("{message}")),
        }
    }
}

fn loads(service_flag: &CachedConnectorServiceFlag<CountingFlags>) -> usize {
    service_flag
        .flags
        .as_ref()
        .unwrap()
        .loads
        .load(Ordering::SeqCst)
}

#[tokio::test]
async fn reads_the_flag_once_per_user_within_the_cache_window() {
    let service_flag = CachedConnectorServiceFlag::new(Some(CountingFlags::new(Ok(true))));

    assert!(service_flag.read(&user()).await.unwrap());
    assert!(service_flag.read(&user()).await.unwrap());
    assert_eq!(loads(&service_flag), 1);
}

#[tokio::test]
async fn a_failed_read_is_an_error_and_is_not_cached() {
    let service_flag =
        CachedConnectorServiceFlag::new(Some(CountingFlags::new(Err("down".to_owned()))));

    assert!(service_flag.read(&user()).await.is_err());
    assert!(service_flag.read(&user()).await.is_err());
    assert_eq!(loads(&service_flag), 2);
}

#[tokio::test]
async fn a_flag_off_reads_off() {
    let service_flag = CachedConnectorServiceFlag::new(Some(CountingFlags::new(Ok(false))));

    assert!(!service_flag.read(&user()).await.unwrap());
}

#[tokio::test]
async fn without_a_flag_provider_nobody_is_flagged() {
    let service_flag = CachedConnectorServiceFlag::<CountingFlags>::new(None);

    assert!(!service_flag.read(&user()).await.unwrap());
}

#[tokio::test]
async fn a_local_rollout_is_on_for_everyone_without_reading_the_flag() {
    let flags = CachedConnectorServiceFlag::new(Some(CountingFlags::new(Ok(false))))
        .with_local_rollout(true);

    assert!(flags.read(&user()).await.unwrap());
    assert_eq!(loads(&flags), 0);
    assert!(
        CachedConnectorServiceFlag::<CountingFlags>::new(None)
            .with_local_rollout(true)
            .read(&user())
            .await
            .unwrap()
    );
}
