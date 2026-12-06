use macro_user_id::user_id::MacroUserIdStr;

use super::*;

fn user(email: &str) -> MacroUserId {
    MacroUserIdStr::try_from_email(email).unwrap()
}

#[test]
fn tokens_are_prefixed_unique_and_name_their_user() {
    let tokens = TestMacroTokens::new();
    let (alice, bob) = (user("alice@example.com"), user("bob@example.com"));
    let a1 = tokens.issue(&alice);
    let a2 = tokens.issue(&alice);
    let b = tokens.issue(&bob);
    assert!(a1.starts_with(MACRO_TOKEN_PREFIX));
    assert!(a1 != a2 && a1 != b);
    assert_eq!(tokens.verify(&a1), Ok(alice.clone()));
    assert_eq!(tokens.verify(&a2), Ok(alice));
    assert_eq!(tokens.verify(&b), Ok(bob));
}

#[test]
fn a_token_means_nothing_to_another_issuer() {
    let alice = user("alice@example.com");
    let token = TestMacroTokens::new().issue(&alice);
    assert_eq!(
        TestMacroTokens::new().verify(&token),
        Err(Error::Invalid(REFUSED.to_owned()))
    );
}

#[test]
fn the_seed_decides_the_tokens() {
    let alice = user("alice@example.com");
    let same = TestMacroTokens::seeded(4).issue(&alice);
    assert_eq!(TestMacroTokens::seeded(4).issue(&alice), same);
    assert_ne!(TestMacroTokens::seeded(5).issue(&alice), same);
}
