use super::ContentKey;

#[test]
fn case_and_whitespace_fold_to_one_key() {
    assert_eq!(
        ContentKey::of("  Burger ", "Buy  a\nBURGER"),
        ContentKey::of("burger", "buy a burger")
    );
}

#[test]
fn title_and_body_are_kept_apart() {
    assert_ne!(ContentKey::of("a b", ""), ContentKey::of("a", "b"));
    assert_ne!(ContentKey::of("burger", ""), ContentKey::of("burgers", ""));
}
