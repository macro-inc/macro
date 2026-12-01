use super::*;
use agent_code_mode::domain::NoGenerativeUi;
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};

#[tokio::test]
async fn only_flagged_people_are_offered_generative_ui() {
    let people: Vec<_> = ["enabled", "disabled", "failure"]
        .map(|name| MacroUserIdStr::try_from(format!("macro|{name}@example.com")).unwrap())
        .into();
    let mut flags = FakeFeatureFlags::default();
    for (person, on) in [(&people[0], true), (&people[1], false)] {
        flags.set(
            person.clone(),
            Ok(FlagSnapshot::new([(
                GENERATIVE_UI_FLAG.into(),
                FlagValue::Boolean(on),
            )])),
        );
    }
    flags.set(people[2].clone(), Err("provider unavailable".into()));
    let policy = FlaggedGenerativeUi::new(flags);

    assert_eq!(policy.offer(&people[0]).await, Offer::GenerativeUi);
    // A second read is answered from the cache.
    assert_eq!(policy.offer(&people[0]).await, Offer::GenerativeUi);
    assert_eq!(policy.offer(&people[1]).await, Offer::Views);
    assert_eq!(policy.offer(&people[2]).await, Offer::Views);
    assert_eq!(NoGenerativeUi.offer(&people[0]).await, Offer::Views);
}
