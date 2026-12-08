use super::*;
use email_core::mailbox::live_pass::LiveImportPass;
use feature_flags_core::fake::FakeFeatureFlags;
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

#[tokio::test]
async fn a_switch_follows_its_flag_and_is_off_while_the_flag_cannot_be_read() {
    let switch = LiveImportPass::default();
    let flag = ServiceFlag {
        key: LIVE_IMPORT_PASS_FLAG,
        context: OUTLOOK_SYNC_CONTEXT,
        name: "outlook import live pass",
        set: |on| switch.set(on),
    };
    let mut on = FakeFeatureFlags::default();
    on.set_service(
        OUTLOOK_SYNC_CONTEXT,
        Ok(FlagSnapshot::new([(
            LIVE_IMPORT_PASS_FLAG.to_owned(),
            FlagValue::Boolean(true),
        )])),
    );
    let mut failing = FakeFeatureFlags::default();
    failing.set_service(OUTLOOK_SYNC_CONTEXT, Err("PostHog is unavailable".into()));

    assert!(feature_flags_core::polling::refresh(&on, &flag, false).await);
    assert!(switch.enabled());
    assert!(!feature_flags_core::polling::refresh(&failing, &flag, false).await);
    assert!(!switch.enabled());
    assert!(feature_flags_core::polling::refresh(&on, &flag, true).await);
    assert!(switch.enabled());
    let mut missing = FakeFeatureFlags::default();
    missing.set_service(OUTLOOK_SYNC_CONTEXT, Ok(FlagSnapshot::new([])));
    assert!(feature_flags_core::polling::refresh(&missing, &flag, false).await);
    assert!(!switch.enabled());
}

#[tokio::test]
async fn removal_recovery_follows_its_own_service_and_is_off_without_the_flag() {
    let switch = email_core::mailbox::lifecycle::RemovalRecovery::default();
    let flag = ServiceFlag {
        key: REMOVAL_RECOVERY_FLAG,
        context: INBOX_LIFECYCLE_CONTEXT,
        name: "inbox removal recovery",
        set: |on| switch.set(on),
    };
    let mut flags = FakeFeatureFlags::default();
    flags.set_service(
        INBOX_LIFECYCLE_CONTEXT,
        Ok(FlagSnapshot::new([(
            REMOVAL_RECOVERY_FLAG.to_owned(),
            FlagValue::Boolean(true),
        )])),
    );
    flags.set_service(OUTLOOK_SYNC_CONTEXT, Ok(FlagSnapshot::new([])));

    assert!(feature_flags_core::polling::refresh(&flags, &flag, false).await);
    assert!(switch.enabled());

    flags.set_service(INBOX_LIFECYCLE_CONTEXT, Ok(FlagSnapshot::new([])));
    assert!(feature_flags_core::polling::refresh(&flags, &flag, false).await);
    assert!(!switch.enabled());
}
