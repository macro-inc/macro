use feature_flags::outbound::fake::FakeFeatureFlags;
use feature_flags::{FlagSnapshot, FlagValue};
use macro_user_id::cowlike::CowLike;

use super::*;

fn person() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|planner@example.com")
        .expect("a valid user id")
        .into_owned()
}

fn flags_for(result: Result<FlagSnapshot, String>) -> FakeFeatureFlags {
    let mut flags = FakeFeatureFlags::default();
    flags.set(person(), result);
    flags
}

fn flag(on: bool) -> Result<FlagSnapshot, String> {
    Ok(FlagSnapshot::new([(
        WHOLE_DAY_DATES_FLAG.to_string(),
        FlagValue::Boolean(on),
    )]))
}

#[tokio::test]
async fn the_flag_turns_whole_days_on_for_that_person() {
    let rollout = whole_day_dates(false, Some(flags_for(flag(true))));

    assert!(rollout.enabled_for(&person()).await);
}

#[tokio::test]
async fn a_flag_that_is_off_missing_or_failing_keeps_whole_days_as_before() {
    for result in [
        flag(false),
        Ok(FlagSnapshot::default()),
        Err("flag service unavailable".to_string()),
    ] {
        let rollout = whole_day_dates(false, Some(flags_for(result.clone())));
        assert!(!rollout.enabled_for(&person()).await, "{result:?}");
    }
}

#[tokio::test]
async fn a_local_stack_has_whole_days_on_and_a_host_without_flags_has_them_off() {
    assert!(
        whole_day_dates(true, Some(flags_for(flag(false))))
            .enabled_for(&person())
            .await
    );
    assert!(
        !whole_day_dates::<FakeFeatureFlags>(false, None)
            .enabled_for(&person())
            .await
    );
}
