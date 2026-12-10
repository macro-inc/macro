use super::PhoneNumber;

#[test]
fn formatted_numbers_normalize_to_one_form() {
    for text in [
        "+1 (202) 555-0143",
        "+1.202.555.0143",
        "001 202 555 0143",
        " +12025550143 ",
    ] {
        assert_eq!(
            PhoneNumber::parse(text).map(|n| n.as_str().to_owned()),
            Some("+12025550143".to_owned())
        );
    }
}

#[test]
fn numbers_without_a_country_code_or_with_extensions_are_rejected() {
    for text in [
        "202 555 0143",
        "+0000000",
        "+1 202 555 0143 ext 2",
        "+1 202 555 0143#2",
        "+1",
        "+1202555014300000",
        "",
        "tel:+12025550143",
    ] {
        assert_eq!(PhoneNumber::parse(text), None);
    }
    assert_eq!(
        PhoneNumber::parse(&format!("+1{}2025550143", " ".repeat(128))),
        None
    );
}

#[test]
fn readable_numbers_keep_the_country_code() {
    assert_eq!(
        PhoneNumber::parse("+12025550143").unwrap().readable(),
        "+1 202-555-0143"
    );
}

#[test]
fn parentheses_never_remove_significant_zero_digits() {
    assert_eq!(
        PhoneNumber::parse("+1 202 555 (0)143").unwrap().as_str(),
        "+12025550143"
    );
}

#[test]
fn validity_follows_the_numbering_plans() {
    assert!(PhoneNumber::parse("+1 (202) 555-0143").unwrap().is_valid());
    assert!(!PhoneNumber::parse("+1 211 555 0143").unwrap().is_valid());
}
