use super::*;

#[test]
fn a_matching_code_is_accepted() {
    assert_eq!(
        refuse_unless_matched(PasswordlessCodeCheck::Matches),
        Ok(())
    );
}

/// A sign-in-only request emails a code only to an address with an account,
/// so a different answer for "no code" would say the address has none.
#[test]
fn a_missing_code_and_a_wrong_one_get_the_same_answer() {
    let missing = refuse_unless_matched(PasswordlessCodeCheck::NoCode);
    assert_eq!(missing, Err((StatusCode::UNAUTHORIZED, "invalid code")));
    assert_eq!(missing, refuse_unless_matched(PasswordlessCodeCheck::Wrong));
}
