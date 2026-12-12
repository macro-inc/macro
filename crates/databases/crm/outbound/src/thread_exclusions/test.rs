use super::*;

#[tokio::test]
async fn private_record_rollout_requires_an_explicit_enabled_snapshot() -> anyhow::Result<()> {
    use crate::record_visibility::FlaggedPrivateRecords;
    use crm_core::model::CrmError;
    use crm_core::record_visibility::{PRIVATE_RECORDS_FLAG, PrivateRecordsGate};
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?.into_owned();
    for (result, expected) in [
        (Ok(FlagSnapshot::default()), Some(false)),
        (Err("unavailable".into()), None),
        (
            Ok(FlagSnapshot::new([(
                PRIVATE_RECORDS_FLAG.into(),
                FlagValue::Boolean(false),
            )])),
            Some(false),
        ),
        (
            Ok(FlagSnapshot::new([(
                PRIVATE_RECORDS_FLAG.into(),
                FlagValue::Boolean(true),
            )])),
            Some(true),
        ),
    ] {
        let mut flags = FakeFeatureFlags::default();
        flags.set(user.clone(), result);
        let enabled = FlaggedPrivateRecords(flags).enabled_for(user.clone()).await;
        match expected {
            Some(expected) => assert_eq!(enabled?, expected),
            None => assert!(
                matches!(enabled, Err(CrmError::PrivateRecordsAvailabilityUnknown)),
                "{enabled:?}"
            ),
        }
    }
    Ok(())
}

#[tokio::test]
async fn private_record_rollout_reads_a_failed_flag_again_before_answering_unknown()
-> anyhow::Result<()> {
    use crate::record_visibility::FlaggedPrivateRecords;
    use crm_core::model::CrmError;
    use crm_core::record_visibility::{PRIVATE_RECORDS_FLAG, PrivateRecordsGate};
    use feature_flags_core::FeatureFlags;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Answers each read with the next answer; an `Err` is a failed read.
    struct Flags(Mutex<VecDeque<Result<bool, &'static str>>>);

    impl FeatureFlags for Flags {
        async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
            let answer = self
                .0
                .lock()
                .expect("answers lock")
                .pop_front()
                .expect("an answer for every read");
            match answer {
                Ok(enabled) => Ok(FlagSnapshot::new([(
                    PRIVATE_RECORDS_FLAG.into(),
                    FlagValue::Boolean(enabled),
                )])),
                Err(message) => Err(rootcause::report!("{message}")),
            }
        }
    }

    let user = MacroUserIdStr::parse_from_str("macro|member@example.com")?.into_owned();
    let timed_out = FlaggedPrivateRecords(Flags(Mutex::new(
        [Err("PostHog request timed out"), Ok(true)].into(),
    )));
    assert!(timed_out.enabled_for(user.clone()).await?);
    assert!(timed_out.0.0.lock().expect("answers lock").is_empty());

    let down = FlaggedPrivateRecords(Flags(Mutex::new(
        [
            Err("PostHog request timed out"),
            Err("PostHog request timed out"),
        ]
        .into(),
    )));
    assert!(matches!(
        down.enabled_for(user.clone()).await,
        Err(CrmError::PrivateRecordsAvailabilityUnknown)
    ));
    assert!(down.0.0.lock().expect("answers lock").is_empty());

    let off = FlaggedPrivateRecords(Flags(Mutex::new([Ok(false), Ok(true)].into())));
    assert!(!off.enabled_for(user).await?);
    assert_eq!(off.0.0.lock().expect("answers lock").len(), 1);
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
