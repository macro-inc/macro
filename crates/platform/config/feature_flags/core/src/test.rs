use super::*;

/// Declared flags without a `dev` value, so every environment reads the
/// source for them.
const ON: Flag = flags::ENABLE_GANTT;
const UNLISTED: Flag = flags::COMPOSIO;
const LAYOUT: Flag = flags::ENABLE_EMAIL_RENDER_CACHE;

#[test]
fn a_snapshot_reads_an_unlisted_key_as_missing() {
    let snapshot = FlagSnapshot::new([(ON.key().to_owned(), FlagValue::Boolean(true))]);

    assert!(snapshot.is_enabled(ON));
    assert_eq!(snapshot.get(UNLISTED), None);
    assert!(!snapshot.is_enabled(UNLISTED));
}

#[test]
fn a_variant_is_enabled_and_readable() {
    let snapshot =
        FlagSnapshot::new([(LAYOUT.key().to_owned(), FlagValue::Variant("test".into()))]);

    assert!(snapshot.is_enabled(LAYOUT));
    assert_eq!(snapshot.variant(LAYOUT), Some("test"));
    assert_eq!(snapshot.variant(UNLISTED), None);
}

/// A source's answer: `enable-activity-feed` (declared `dev: true`) off,
/// `composio` (no `dev` value) on.
fn answer() -> FlagSnapshot {
    FlagSnapshot::new([
        (
            flags::ENABLE_ACTIVITY_FEED.key().to_owned(),
            FlagValue::Boolean(false),
        ),
        (flags::COMPOSIO.key().to_owned(), FlagValue::Boolean(true)),
    ])
}

#[test]
fn the_generated_consts_carry_the_files_key_and_dev_value() {
    assert_eq!(flags::ENABLE_ACTIVITY_FEED.key(), "enable-activity-feed");
    assert_eq!(flags::ENABLE_ACTIVITY_FEED.dev(), Some(true));
    assert_eq!(flags::COMPOSIO.dev(), None);
    assert_eq!(
        flags::ENABLE_ACTIVITY_FEED.to_string(),
        "enable-activity-feed"
    );
}

#[test]
fn hosted_dev_reads_dev_values_over_the_source_and_the_source_for_the_rest() {
    let snapshot = answer().in_hosted_dev();

    assert!(snapshot.is_enabled(flags::ENABLE_ACTIVITY_FEED));
    assert!(snapshot.is_enabled(flags::COMPOSIO));
    assert!(
        FlagSnapshot::default()
            .in_hosted_dev()
            .is_enabled(flags::ENABLE_AGENT_UPDATES)
    );
    assert!(
        !FlagSnapshot::default()
            .in_hosted_dev()
            .is_enabled(flags::COMPOSIO)
    );
}

#[test]
fn elsewhere_a_snapshot_reads_the_source_without_dev_values() {
    let snapshot = answer();

    assert!(!snapshot.is_enabled(flags::ENABLE_ACTIVITY_FEED));
    assert!(snapshot.is_enabled(flags::COMPOSIO));
    assert!(!FlagSnapshot::default().is_enabled(flags::ENABLE_AGENT_UPDATES));
}
