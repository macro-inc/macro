use feature_flags::outbound::fake::FakeFeatureFlags;
use feature_flags::{FlagSnapshot, FlagValue};
use strum::IntoEnumIterator;

use super::*;
use crate::domain::ports::ImportsOff;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
}

fn flags(enabled: bool) -> FakeFeatureFlags {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user(),
        Ok(FlagSnapshot::new([(
            "enable-google-drive-import".to_owned(),
            FlagValue::Boolean(enabled),
        )])),
    );
    flags
}

#[tokio::test]
async fn an_import_without_a_rollout_flag_is_on_even_when_flags_cannot_load() {
    let mut failing = FakeFeatureFlags::default();
    failing.set(user(), Err("PostHog is down".to_owned()));
    let flagged = FlaggedImports(failing);

    for source in ImportSource::iter().filter(|source| source.rollout_flag().is_none()) {
        assert!(flagged.enabled_for(&user(), source).await, "{source:?}");
        assert!(ImportsOff.enabled_for(&user(), source).await, "{source:?}");
    }
}

#[tokio::test]
async fn google_drive_waits_on_its_flag() {
    let drive = ImportSource::GoogleDrive;
    assert_eq!(drive.rollout_flag(), Some("enable-google-drive-import"));

    assert!(
        FlaggedImports(flags(true))
            .enabled_for(&user(), drive)
            .await
    );
    assert!(
        !FlaggedImports(flags(false))
            .enabled_for(&user(), drive)
            .await
    );
    assert!(!ImportsOff.enabled_for(&user(), drive).await);

    let mut failing = FakeFeatureFlags::default();
    failing.set(user(), Err("PostHog is down".to_owned()));
    assert!(!FlaggedImports(failing).enabled_for(&user(), drive).await);
}
