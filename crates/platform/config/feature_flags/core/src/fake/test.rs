use super::*;
use crate::{Flag, FlagValue};

const CODE: Flag = Flag::undeclared("code");
const LAYOUT: Flag = Flag::undeclared("layout");
const MISSING: Flag = Flag::undeclared("missing");

#[tokio::test]
async fn user_results_are_isolated_and_snapshots_remain_stable() {
    let alice = MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap();
    let bob = MacroUserIdStr::parse_from_str("macro|bob@example.com").unwrap();
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        alice.clone(),
        Ok(FlagSnapshot::new([
            ("code".into(), FlagValue::Boolean(true)),
            ("layout".into(), FlagValue::Variant("compact".into())),
        ])),
    );
    flags.set(
        bob.clone(),
        Ok(FlagSnapshot::new([(
            "code".into(),
            FlagValue::Boolean(false),
        )])),
    );

    let snapshot = flags.load(&alice).await.unwrap();
    let bob_snapshot = flags.load(&bob).await.unwrap();
    assert!(snapshot.is_enabled(CODE));
    assert!(snapshot.is_enabled(LAYOUT));
    assert_eq!(snapshot.variant(LAYOUT), Some("compact"));
    assert!(!bob_snapshot.is_enabled(CODE));
    assert_eq!(bob_snapshot.get(CODE), Some(&FlagValue::Boolean(false)));
    assert_eq!(bob_snapshot.variant(CODE), None);
    assert!(!bob_snapshot.is_enabled(MISSING));
    assert_eq!(bob_snapshot.get(MISSING), None);

    flags.set(alice.clone(), Ok(FlagSnapshot::default()));
    assert!(snapshot.is_enabled(CODE));
    assert!(!flags.load(&alice).await.unwrap().is_enabled(CODE));
}

#[tokio::test]
async fn load_errors_are_not_successful_empty_snapshots() {
    let user = MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap();
    let mut flags = FakeFeatureFlags::default();
    assert!(flags.load(&user).await.is_err());
    flags.set(user.clone(), Err("provider unavailable".into()));
    assert!(flags.load(&user).await.is_err());
    flags.set(user.clone(), Ok(FlagSnapshot::default()));
    assert_eq!(flags.load(&user).await.unwrap(), FlagSnapshot::default());
}
