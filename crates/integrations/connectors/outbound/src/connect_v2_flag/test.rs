use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com").unwrap()
}

/// Answers every load with `answer`, counting the loads.
struct CountingFlags {
    answer: Result<RolloutFlags, String>,
    loads: AtomicUsize,
}

impl CountingFlags {
    fn new(answer: Result<RolloutFlags, String>) -> Self {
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
            Ok(flags) => Ok(FlagSnapshot::new([
                (
                    CONNECT_V2_FLAG_KEY.to_owned(),
                    FlagValue::Boolean(flags.connect_v2),
                ),
                (NANGO_FLAG_KEY.to_owned(), FlagValue::Boolean(flags.nango)),
                (
                    COMPOSIO_FLAG_KEY.to_owned(),
                    FlagValue::Boolean(flags.composio),
                ),
            ])),
            Err(message) => Err(rootcause::report!("{message}")),
        }
    }
}

const OFF: RolloutFlags = RolloutFlags {
    connect_v2: false,
    nango: false,
    composio: false,
};
const CONNECT_V2: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: false,
    composio: false,
};
const BOTH: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: true,
    composio: false,
};
const ALL: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: true,
    composio: true,
};
const COMPOSIO: RolloutFlags = RolloutFlags {
    connect_v2: true,
    nango: false,
    composio: true,
};

fn loads(flag: &CachedRolloutFlags<CountingFlags>) -> usize {
    flag.flags.as_ref().unwrap().loads.load(Ordering::SeqCst)
}

#[tokio::test]
async fn reads_the_flags_once_per_user_within_the_cache_window() {
    let flag = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(BOTH))));

    assert_eq!(flag.read(&user()).await.unwrap(), BOTH);
    assert_eq!(flag.read(&user()).await.unwrap(), BOTH);
    assert_eq!(loads(&flag), 1);
}

#[tokio::test]
async fn a_failed_read_is_an_error_and_is_not_cached() {
    let flag = CachedRolloutFlags::new(Some(CountingFlags::new(Err("down".to_owned()))));

    assert!(flag.read(&user()).await.is_err());
    assert!(flag.read(&user()).await.is_err());
    assert_eq!(loads(&flag), 2);
}

#[tokio::test]
async fn each_flag_reads_its_own_key() {
    let off = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(OFF))));
    let connect_v2 = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(CONNECT_V2))));
    let composio = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(COMPOSIO))));

    assert_eq!(off.read(&user()).await.unwrap(), OFF);
    assert_eq!(connect_v2.read(&user()).await.unwrap(), CONNECT_V2);
    assert_eq!(composio.read(&user()).await.unwrap(), COMPOSIO);
}

#[tokio::test]
async fn without_a_flag_provider_nobody_is_flagged() {
    let flag = CachedRolloutFlags::<CountingFlags>::new(None);

    assert_eq!(flag.read(&user()).await.unwrap(), OFF);
}

#[tokio::test]
async fn a_local_stack_puts_everyone_on_without_reading_the_provider() {
    let flag = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(OFF))))
        .everyone_on_connect_v2(true)
        .everyone_on_nango(true)
        .everyone_on_composio(true);

    assert_eq!(flag.read(&user()).await.unwrap(), ALL);
    assert_eq!(loads(&flag), 0);
}

#[tokio::test]
async fn a_local_composio_switch_still_reads_the_rest_from_the_provider() {
    let flag =
        CachedRolloutFlags::new(Some(CountingFlags::new(Ok(BOTH)))).everyone_on_composio(true);

    assert_eq!(flag.read(&user()).await.unwrap(), ALL);
    assert_eq!(loads(&flag), 1);
}

#[tokio::test]
async fn a_local_connect_v2_switch_still_reads_nango_from_the_provider() {
    let flag = CachedRolloutFlags::new(Some(CountingFlags::new(Ok(RolloutFlags {
        connect_v2: false,
        nango: true,
        composio: false,
    }))))
    .everyone_on_connect_v2(true);

    assert_eq!(flag.read(&user()).await.unwrap(), BOTH);
}

#[tokio::test]
async fn a_local_switch_holds_through_a_provider_outage() {
    let flag = CachedRolloutFlags::new(Some(CountingFlags::new(Err("down".to_owned()))))
        .everyone_on_connect_v2(true);

    assert_eq!(flag.read(&user()).await.unwrap(), CONNECT_V2);
}
