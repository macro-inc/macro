use feature_flags::domain::{FlagSnapshot, FlagValue};
use feature_flags::outbound::fake::FakeFeatureFlags;
use strum::IntoEnumIterator;

use super::*;
use crate::domain::ports::ImportsOff;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").unwrap()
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

/// ClickUp waits on `enable-clickup-import`: off without a flag client, off
/// when flags fail to load or the flag is missing, on only when it is on.
#[tokio::test]
async fn clickup_waits_on_its_flag() {
    assert_eq!(
        ImportSource::Clickup.rollout_flag(),
        Some("enable-clickup-import")
    );
    assert!(!ImportsOff.enabled_for(&user(), ImportSource::Clickup).await);

    let mut failing = FakeFeatureFlags::default();
    failing.set(user(), Err("PostHog is down".to_owned()));
    assert!(
        !FlaggedImports(failing)
            .enabled_for(&user(), ImportSource::Clickup)
            .await
    );

    let mut missing = FakeFeatureFlags::default();
    missing.set(user(), Ok(FlagSnapshot::default()));
    assert!(
        !FlaggedImports(missing)
            .enabled_for(&user(), ImportSource::Clickup)
            .await
    );

    let mut on = FakeFeatureFlags::default();
    on.set(
        user(),
        Ok(FlagSnapshot::new([(
            "enable-clickup-import".to_owned(),
            FlagValue::Boolean(true),
        )])),
    );
    assert!(
        FlaggedImports(on)
            .enabled_for(&user(), ImportSource::Clickup)
            .await
    );
}

/// HubSpot's logged activities wait on their own flag, though HubSpot's
/// records wait on none.
#[tokio::test]
async fn hubspot_activities_wait_on_their_flag() {
    assert!(!ImportsOff.hubspot_activities(&user()).await);

    let mut failing = FakeFeatureFlags::default();
    failing.set(user(), Err("PostHog is down".to_owned()));
    assert!(!FlaggedImports(failing).hubspot_activities(&user()).await);

    let mut missing = FakeFeatureFlags::default();
    missing.set(user(), Ok(FlagSnapshot::default()));
    let flagged = FlaggedImports(missing);
    assert!(!flagged.hubspot_activities(&user()).await);
    assert!(flagged.enabled_for(&user(), ImportSource::Hubspot).await);

    let mut on = FakeFeatureFlags::default();
    on.set(
        user(),
        Ok(FlagSnapshot::new([(
            "enable-hubspot-activity-import".to_owned(),
            FlagValue::Boolean(true),
        )])),
    );
    assert!(FlaggedImports(on).hubspot_activities(&user()).await);
}
