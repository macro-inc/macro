use crate::table::{SecretPattern, compile, parse};
use crate::{KnownSecret, MASK_START, Masker, SHAPES_JSON, SecretKind, mask, mask_labelled};
use proptest::prelude::*;
use serde::Deserialize;
use strum::IntoEnumIterator;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    name: String,
    text: Vec<String>,
    label: Option<String>,
    known: Option<Vec<FixtureSecret>>,
    expected: Option<Vec<String>>,
    count: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FixtureSecret {
    name: Option<String>,
    value: Vec<String>,
}

fn fixtures() -> Vec<Fixture> {
    serde_json::from_str(include_str!("../fixtures.json")).expect("fixtures.json parses")
}

#[test]
fn every_fixture_masks_as_written() {
    let mut failures = Vec::new();
    for fixture in fixtures() {
        let text = fixture.text.concat();
        let values: Vec<(Option<String>, String)> = fixture
            .known
            .iter()
            .flatten()
            .map(|secret| (secret.name.clone(), secret.value.concat()))
            .collect();
        let masker = Masker::new(values.iter().map(|(name, value)| KnownSecret {
            name: name.as_deref(),
            value,
        }));
        let label = fixture.label.as_deref().unwrap_or("");
        let masked = masker.mask_labelled(&text, label);

        let expected = fixture
            .expected
            .as_deref()
            .map_or_else(|| text.clone(), <[String]>::concat);
        let count = fixture.count.unwrap_or(0);
        if masked.text != expected || masked.count != count {
            failures.push(format!(
                "{}:\n  got      {:?} ({})\n  expected {:?} ({count})",
                fixture.name, masked.text, masked.count, expected
            ));
        }

        let again = masker.mask_labelled(&masked.text, label);
        if again.count != 0 {
            failures.push(format!(
                "{}: masked again, {:?} became {:?}",
                fixture.name, masked.text, again.text
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn the_table_has_one_shape_per_kind_and_compiles() {
    let table = parse(SHAPES_JSON).expect("shapes.json parses");
    for kind in SecretKind::iter() {
        let shapes = table
            .shapes
            .iter()
            .filter(|shape| shape.kind == kind)
            .count();
        assert_eq!(shapes, 1, "{kind}");
    }
    if let Err(error) = compile(table) {
        panic!("{error:?}");
    }
}

#[test]
fn no_shape_is_written_to_match_a_mask() {
    let table = parse(SHAPES_JSON).expect("shapes.json parses");
    for shape in table.shapes {
        if let SecretPattern::Pattern { pattern } = shape.secret {
            let secret = regex::Regex::new(&format!("^(?:{pattern})")).expect("compiles");
            assert!(!secret.is_match(MASK_START), "{}", shape.kind);
        }
    }
}

#[test]
fn find_shapes_reports_shapes_and_leaves_random_ids() {
    let text = format!(
        "key xox{} and tool toolu_01AbCdEfGhIjKlMnOpQrStUv",
        "b-1234567890-abcdefghij"
    );
    let found = crate::find_shapes(&text);
    assert_eq!(
        found,
        vec![crate::FoundSecret {
            kind: SecretKind::SlackToken,
            hint: "xoxb-",
            secret: "1234567890-abcdefghij",
        }]
    );
}

#[test]
fn find_shapes_reports_a_secret_in_another_shapes_hint() {
    let token = format!("xox{}", "b-1234567890-abcdefghij");
    let text = format!("db+{token}://u:pw@host");
    let found = crate::find_shapes(&text);
    assert_eq!(
        found,
        vec![
            crate::FoundSecret {
                kind: SecretKind::SlackToken,
                hint: "xoxb-",
                secret: "1234567890-abcdefghij",
            },
            crate::FoundSecret {
                kind: SecretKind::UrlPassword,
                hint: &format!("db+{token}://"),
                secret: "u:pw",
            },
        ]
    );
}

#[test]
fn mask_known_masks_the_known_values_and_no_shape() {
    let token = format!("xox{}", "b-1234567890-abcdefghij");
    let text = format!(r#"{{"key":"header-value-0123456789","note":"{token}"}}"#);
    let masker = Masker::new([KnownSecret {
        name: None,
        value: "header-value-0123456789",
    }]);
    let masked = masker.mask_known(&text);
    assert_eq!(
        masked.text,
        format!(r#"{{"key":"…[redacted]","note":"{token}"}}"#)
    );
    assert_eq!(masked.count, 1);
}

#[test]
fn text_with_nothing_to_mask_is_borrowed() {
    let masked = mask("nothing secret here");
    assert!(matches!(masked.text, std::borrow::Cow::Borrowed(_)));
}

#[test]
fn a_label_naming_a_secret_masks_hex() {
    let hex = "8f14e45fceea167a5a36dedd4bea2543";
    assert_eq!(mask_labelled(hex, "SIGNING_SECRET").count, 1);
    assert_eq!(mask_labelled(hex, "commit").count, 0);
}

/// Each candidate costs at most a `longestMatch` window, so these stay
/// linear even where every shape's `holds` check fails.
#[test]
fn long_texts_made_to_be_slow_are_masked_quickly() {
    let texts = [
        format!("{}{}", "a-".repeat(200_000), "Ab3".repeat(100_000)),
        "sk- sk_live_ Bearer eyJ. ".repeat(20_000),
        format!("-----BEGIN {}-----\n", "PRIVATE KEY").repeat(20_000),
        "a.".repeat(200_000),
        format!("x{}", "Xsk-ant-".repeat(50_000)),
        "password=".repeat(10_000),
        "a://b:".repeat(50_000),
        "cookie:".repeat(10_000),
        "bearer abcdefghijklmnopqrstuv ".repeat(20_000),
        format!("a+xox{}://u:p@", "b-1234567890").repeat(20_000),
        format!("-----BEGIN AKIA{} PRIVATE KEY-----\n", "1234567890ABCDEF").repeat(20_000),
        format!("{}/", "Ab3+Cd4-Ef5_Gh6+Ij7-Kl8").repeat(50_000),
    ];
    for text in texts {
        let started = std::time::Instant::now();
        mask(&text);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(2),
            "{}",
            &text[..12]
        );
    }
}

/// Text made of the pieces secrets and masks are made of.
fn pieces() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        Just("xoxb-".to_owned()),
        Just("sk-ant-".to_owned()),
        Just("ghp_".to_owned()),
        Just("AKIA".to_owned()),
        Just("Bearer ".to_owned()),
        Just("Authorization: ".to_owned()),
        Just("password=".to_owned()),
        Just("postgres://u:".to_owned()),
        Just("@".to_owned()),
        Just(format!("-----BEGIN {}-----", "PRIVATE KEY")),
        Just("eyJ".to_owned()),
        Just("data:image/png;base64,".to_owned()),
        Just("https://a.example/".to_owned()),
        Just("\\n".to_owned()),
        Just(MASK_START.to_owned()),
        "[A-Za-z0-9_+/=.-]{1,40}",
        "[ \n\"':;,]{1,3}",
        "\\PC{1,4}",
    ];
    prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
}

/// Text where a hint that is kept may hold another shape: a URL's scheme,
/// a private key's label, a header's name and scheme.
fn hints_holding_shapes() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        "[a-z]{1,3}[+.-]",
        "xox[bp]-[a-z0-9-]{10,14}",
        "glpat-[a-z0-9]{20}",
        "AKIA[A-Z0-9]{16}",
        Just("://u:p@".to_owned()),
        Just("://".to_owned()),
        Just("@".to_owned()),
        Just("-----BEGIN ".to_owned()),
        Just(format!(" {}-----\n", "PRIVATE KEY")),
        Just("Proxy-Authorization: Bearer ".to_owned()),
        Just("x-api-key=".to_owned()),
        Just(MASK_START.to_owned()),
        "[A-Za-z0-9 ]{1,8}",
    ];
    prop::collection::vec(piece, 0..8).prop_map(|pieces| pieces.concat())
}

/// Runs of token characters split by `/`, some pieces long and random
/// enough to mask and some not.
fn slashed_runs() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        3 => "[A-Za-z0-9_+-]{1,30}",
        2 => Just("/".to_owned()),
        1 => Just("=".to_owned()),
        1 => Just(" ".to_owned()),
        1 => Just(MASK_START.to_owned()),
    ];
    prop::collection::vec(piece, 0..12).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    #[test]
    fn masking_twice_masks_nothing_more(text in pieces()) {
        let once = mask(&text);
        let twice = mask(&once.text);
        prop_assert_eq!(twice.count, 0, "{:?} became {:?}", text, once.text);
        prop_assert_eq!(twice.text.as_ref(), once.text.as_ref());
    }

    #[test]
    fn masking_twice_masks_nothing_more_in_kept_hints(text in hints_holding_shapes()) {
        let once = mask(&text);
        let twice = mask(&once.text);
        prop_assert_eq!(twice.count, 0, "{:?} became {:?}", text, once.text);
        prop_assert_eq!(twice.text.as_ref(), once.text.as_ref());
    }

    #[test]
    fn masking_twice_masks_nothing_more_in_slashed_runs(text in slashed_runs()) {
        let once = mask(&text);
        let twice = mask(&once.text);
        prop_assert_eq!(twice.count, 0, "{:?} became {:?}", text, once.text);
        prop_assert_eq!(twice.text.as_ref(), once.text.as_ref());
    }

    #[test]
    fn a_known_secret_never_survives(text in pieces(), secret in "[A-Za-z0-9]{8,24}") {
        let text = format!("{text}{secret}{text}");
        let masker = Masker::new([KnownSecret { name: Some("S"), value: &secret }]);
        let masked = masker.mask(&text);
        prop_assert!(!masked.text.contains(secret.as_str()));
    }
}
