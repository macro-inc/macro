//! The rollout reads the shared flag key and fails closed.
use feature_flags_core::{FlagSnapshot, FlagValue, fake::FakeFeatureFlags};
use macro_user_id::user_id::MacroUserIdStr;
use message_translation_core::{TRANSLATION_FLAG, TranslationRollout};

use super::FlagTranslationRollout;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|reader@example.com").unwrap()
}

#[tokio::test]
async fn on_only_when_the_flag_is_on_for_the_caller() {
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user(),
        Ok(FlagSnapshot::new([(
            TRANSLATION_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    assert!(FlagTranslationRollout(Some(flags)).enabled(&user()).await);

    let mut flags = FakeFeatureFlags::default();
    flags.set(user(), Ok(FlagSnapshot::default()));
    assert!(!FlagTranslationRollout(Some(flags)).enabled(&user()).await);
}

#[tokio::test]
async fn off_without_a_flag_client_or_a_readable_flag() {
    assert!(
        !FlagTranslationRollout::<FakeFeatureFlags>(None)
            .enabled(&user())
            .await
    );
    // An unconfigured user reads as a failed load.
    assert!(
        !FlagTranslationRollout(Some(FakeFeatureFlags::default()))
            .enabled(&user())
            .await
    );
}
