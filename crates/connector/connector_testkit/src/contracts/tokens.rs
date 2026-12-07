//! The `MacroTokens` contract.

use connector_core::model::{Error, MacroUserId};
use connector_core::ports::outbound::MacroTokens;

/// `valid` names `user`; empty, garbage and altered tokens are refused.
///
/// Case by case (each panics as `macro_tokens/<case>`):
///
/// - `valid`: `valid` names `user`, every time (a token isn't single use),
///   through `verify` and `verify_caller` alike.
/// - `refused`: the empty string, garbage, and `valid` with a character
///   changed at its start or middle, cut short, doubled, with a character
///   inserted, or in other case, are each `Error::Invalid` from both.
pub fn macro_tokens<U: MacroTokens + ?Sized>(tokens: &U, valid: &str, user: &MacroUserId) {
    accepted(tokens, valid, user);
    refused(tokens, valid);
}

fn accepted<U: MacroTokens + ?Sized>(tokens: &U, valid: &str, user: &MacroUserId) {
    const CASE: &str = "valid";
    for attempt in 1..=2 {
        let got = tokens.verify(valid);
        assert_eq!(
            got.as_ref(),
            Ok(user),
            "macro_tokens/{CASE}: the valid token must name {user} (attempt {attempt})"
        );
        let caller = tokens.verify_caller(valid);
        assert_eq!(
            caller.as_ref().map(|c| &c.user),
            Ok(user),
            "macro_tokens/{CASE}: verify_caller must name the user verify names (attempt {attempt})"
        );
    }
}

/// `s` with the character at `at` (a char index) replaced by one that differs.
fn changed_at(s: &str, at: usize) -> String {
    s.chars()
        .enumerate()
        .map(|(i, c)| match (i == at, c) {
            (false, c) => c,
            (true, 'A') => 'B',
            (true, _) => 'A',
        })
        .collect()
}

fn refused<U: MacroTokens + ?Sized>(tokens: &U, valid: &str) {
    const CASE: &str = "refused";
    let len = valid.chars().count();
    let middle = len / 2;
    let mut bad: Vec<(&str, String)> = vec![
        ("the empty string", String::new()),
        ("garbage", "not-a-token".into()),
        (
            "a JWT-shaped forgery",
            "eyJhbGciOiJub25lIn0.eyJzdWIiOiJ4In0.".into(),
        ),
        (
            "the valid token with its first character changed",
            changed_at(valid, 0),
        ),
        (
            "the valid token with its middle character changed",
            changed_at(valid, middle),
        ),
        ("the valid token doubled", format!("{valid}{valid}")),
        (
            "the valid token with a character inserted in the middle",
            valid
                .chars()
                .take(middle)
                .chain(std::iter::once('A'))
                .chain(valid.chars().skip(middle))
                .collect(),
        ),
    ];
    if len > 8 {
        bad.push((
            "the valid token cut short",
            valid.chars().take(len - 4).collect(),
        ));
    }
    for (what, other_case) in [
        ("the valid token upper-cased", valid.to_uppercase()),
        ("the valid token lower-cased", valid.to_lowercase()),
    ] {
        if other_case != valid {
            bad.push((what, other_case));
        }
    }
    for (what, token) in bad {
        match tokens.verify(&token) {
            Err(Error::Invalid(_)) => {}
            Err(other) => panic!("macro_tokens/{CASE}: {what} must be Invalid, got {other:?}"),
            Ok(named) => {
                panic!("macro_tokens/{CASE}: {what} must be refused, but it named {named}")
            }
        }
        assert!(
            matches!(tokens.verify_caller(&token), Err(Error::Invalid(_))),
            "macro_tokens/{CASE}: verify_caller must refuse {what} as verify does"
        );
    }
}
