use super::{PLANS, Plan, is_valid};

fn patterns(plan: &Plan) -> impl Iterator<Item = &super::Pattern> {
    std::iter::once(&plan.national_number)
        .chain(&plan.prefix_for_parsing)
        .chain(&plan.leading_digits)
        .chain(
            plan.types
                .iter()
                .flatten()
                .flatten()
                .filter_map(|kind| kind.pattern.as_ref()),
        )
}

#[test]
fn every_pattern_in_the_metadata_compiles() {
    let plans = PLANS.as_ref().expect("metadata.min.json loads");
    assert!(plans.regions.len() > 200);
    assert!(plans.non_geographic.contains_key("800"));
    for (id, plan) in plans.regions.iter().chain(&plans.non_geographic) {
        for pattern in patterns(plan) {
            assert!(pattern.regex().is_some(), "{id}: {}", pattern.source);
        }
    }
}

/// Verdicts of libphonenumber-js 1.13.18
/// `parsePhoneNumberFromString('+' + digits).isValid()` with min metadata.
#[test]
fn verdicts_match_the_web_phone_field() {
    for (digits, valid) in [
        // Each region's example mobile number.
        ("12015550123", true),
        ("15062345678", true),
        ("447400123456", true),
        ("4915123456789", true),
        ("918123456789", true),
        ("5511961234567", true),
        ("33612345678", true),
        ("819012345678", true),
        ("43664123456", true),
        // Regions sharing a calling code, told apart by leading digits or types.
        ("12684641234", true),
        ("16845550199", true),
        ("447797712345", true),
        ("77710009998", true),
        ("79123456789", true),
        ("4740612345", true),
        ("61412345678", true),
        // Non-geographic calling codes.
        ("80012345678", true),
        ("979123456789", true),
        // A national trunk prefix kept after the calling code is dropped.
        ("4407400123456", true),
        // Argentina's mobile `15` becomes `9` by the transform rule.
        ("541115123456", true),
        // Russia's trunk-like area codes keep their `8`.
        ("78432123456", true),
        // A North American area code starting with 1.
        ("11234567890", false),
        ("1202555014", false),
        ("12684641234567", false),
        ("447400123", false),
        ("4474001234567", false),
        ("4911", false),
        ("915123456", false),
        ("55110123456", false),
        ("7843212345", false),
        ("79123456789012", false),
        ("80012", false),
        ("99912345678", false),
        ("2800123456", false),
        ("61012345678", false),
    ] {
        assert_eq!(is_valid(digits), valid, "+{digits}");
    }
}

#[test]
fn numbers_without_a_known_calling_code_are_invalid() {
    for digits in ["", "0", "0123456789", "2800123456", "999"] {
        assert!(!is_valid(digits), "+{digits}");
    }
}
