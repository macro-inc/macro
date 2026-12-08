use super::*;

#[tokio::test]
async fn private_record_rollout_requires_an_explicit_enabled_snapshot() -> anyhow::Result<()> {
    use crate::record_visibility::FlaggedPrivateRecords;
    use crm_core::record_visibility::{PRIVATE_RECORDS_FLAG, PrivateRecordsGate};
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?.into_owned();
    for (result, expected) in [
        (Ok(FlagSnapshot::default()), false),
        (Err("unavailable".into()), false),
        (
            Ok(FlagSnapshot::new([(
                PRIVATE_RECORDS_FLAG.into(),
                FlagValue::Boolean(false),
            )])),
            false,
        ),
        (
            Ok(FlagSnapshot::new([(
                PRIVATE_RECORDS_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
            true,
        ),
    ] {
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), result);
        assert_eq!(
            FlaggedPrivateRecords(flags).enabled_for(user.clone()).await,
            expected
        );
    }
    Ok(())
}
use macro_user_id::cowlike::CowLike;
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};

#[tokio::test]
async fn writes_require_an_explicit_enabled_flag_and_fail_closed() {
    let user = MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned();
    for (result, expected) in [
        (Ok(FlagSnapshot::default()), false),
        (Err("flag evaluation unavailable".into()), false),
        (
            Ok(FlagSnapshot::new([(
                ENABLE_CRM_THREAD_EXCLUSIONS.into(),
                FlagValue::Boolean(false),
            )])),
            false,
        ),
        (
            Ok(FlagSnapshot::new([(
                ENABLE_CRM_THREAD_EXCLUSIONS.into(),
                FlagValue::Boolean(true),
            )])),
            true,
        ),
    ] {
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), result);
        assert_eq!(
            FlaggedThreadExclusions(flags)
                .enabled_for(user.clone())
                .await,
            expected
        );
    }
}
