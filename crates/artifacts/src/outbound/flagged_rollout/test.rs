use super::*;
use feature_flags::outbound::fake::FakeFeatureFlags;
use feature_flags::{FlagSnapshot, FlagValue};

fn alice() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap()
}

fn flags(result: Result<FlagSnapshot, String>) -> FakeFeatureFlags {
    let mut flags = FakeFeatureFlags::default();
    flags.set(alice(), result);
    flags
}

fn snapshot(enabled: bool) -> FlagSnapshot {
    FlagSnapshot::new([(ENABLE_ARTIFACTS.into(), FlagValue::Boolean(enabled))])
}

#[tokio::test]
async fn follows_the_flag_per_person() {
    let on = FlaggedArtifacts::new(flags(Ok(snapshot(true))));
    let off = FlaggedArtifacts::new(flags(Ok(snapshot(false))));

    assert!(on.enabled_for(&alice()).await);
    assert!(!off.enabled_for(&alice()).await);
}

#[tokio::test]
async fn a_failed_load_counts_as_off() {
    let rollout = FlaggedArtifacts::new(flags(Err("unreachable".into())));

    assert!(!rollout.enabled_for(&alice()).await);
}

#[tokio::test]
async fn on_for_everyone_ignores_the_flag() {
    let off = FlaggedArtifacts::on_for_everyone(flags(Ok(snapshot(false))));
    let failing = FlaggedArtifacts::on_for_everyone(flags(Err("unreachable".into())));

    assert!(off.enabled_for(&alice()).await);
    assert!(failing.enabled_for(&alice()).await);
}
