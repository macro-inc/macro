use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::*;

#[test]
fn same_seed_same_canaries() {
    let (a, b) = (Canaries::new(7), Canaries::new(7));
    assert_eq!(a.mint("access"), b.mint("access"));
    assert_ne!(a.mint("access"), Canaries::new(8).mint("access"));
}

#[test]
fn canaries_are_unique_and_safe() {
    let c = Canaries::new(1);
    let minted: Vec<String> = (0..500).map(|i| c.mint(&format!("Key {i}"))).collect();
    let unique: std::collections::BTreeSet<_> = minted.iter().collect();
    assert_eq!(unique.len(), minted.len());
    assert!(minted.iter().all(|m| {
        m.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    }));
}

#[test]
fn finds_raw_and_base64_forms() {
    let c = Canaries::new(2);
    let secret = c.mint("password");
    assert_eq!(c.found_in(&format!("x{secret}y")), vec![secret.clone()]);
    for prefix in ["", "u:", "us:"] {
        let basic = STANDARD.encode(format!("{prefix}{secret}"));
        assert_eq!(
            c.found_in(&format!("Authorization: Basic {basic}")),
            vec![secret.clone()],
            "{prefix:?}"
        );
    }
    assert!(c.found_in("nothing here").is_empty());
}

#[test]
#[should_panic(expected = "leaked canary secrets")]
fn assert_absent_names_the_leak() {
    let c = Canaries::new(3);
    let s = c.mint("refresh");
    c.assert_absent("an event", &format!("Event {{ token: {s} }}"));
}

/// The vendor's app key, as the PEM it hands out.
fn app_key_pem(der: &[u8]) -> String {
    use rsa::pkcs1::{DecodeRsaPrivateKey, EncodeRsaPrivateKey, LineEnding};
    rsa::RsaPrivateKey::from_pkcs1_der(der)
        .unwrap()
        .to_pkcs1_pem(LineEnding::LF)
        .unwrap()
        .to_string()
}

const APP_KEY_DER: &[u8] = include_bytes!("../../fixtures/keys/github_app.der");
const OTHER_KEY_DER: &[u8] = include_bytes!("../../fixtures/keys/untrusted.der");

#[test]
fn a_registered_pem_is_found_by_any_line_or_reencoding() {
    let c = Canaries::new(4);
    let pem = app_key_pem(APP_KEY_DER);
    c.register(&pem);
    let found = |text: &str| c.found_in(text) == vec![pem.clone()];

    assert!(found(&pem));
    assert!(
        found(&format!("key: {pem:?}")),
        "Debug escapes the newlines"
    );
    let lines: Vec<&str> = pem_lines(&pem).collect();
    assert!(lines.len() > 5);
    for line in lines.iter().filter(|l| l.len() >= MIN_FRAGMENT) {
        assert!(found(&format!("leaked {line} here")), "{line}");
    }
    let percent = lines
        .iter()
        .map(|l| url::form_urlencoded::byte_serialize(l.as_bytes()).collect::<String>())
        .find(|p| p.contains('%'))
        .expect("a line with + or /");
    assert!(found(&format!("?key={percent}")), "percent-encoded");

    let der = pem_body(&pem).unwrap();
    assert_eq!(der, APP_KEY_DER);
    assert!(
        found(&STANDARD.encode(&der)),
        "the DER's base64 on one line"
    );
    assert!(found(&URL_SAFE_NO_PAD.encode(&der)), "URL-safe");
    for skip in 1..3 {
        let mut shifted = vec![b'x'; skip];
        shifted.extend_from_slice(&der);
        assert!(found(&STANDARD.encode(&shifted)), "at alignment {skip}");
    }
    let hex: String = der.iter().map(|b| format!("{b:02x}")).collect();
    assert!(found(&hex), "hex");
}

#[test]
fn another_key_is_not_mistaken_for_a_registered_one() {
    let c = Canaries::new(5);
    c.register(&app_key_pem(APP_KEY_DER));
    let other = app_key_pem(OTHER_KEY_DER);
    assert!(c.found_in(&other).is_empty());
    assert!(c.found_in(&STANDARD.encode(OTHER_KEY_DER)).is_empty());
    let canary = c.mint("token");
    assert_eq!(c.found_in(&STANDARD.encode(&canary)), vec![canary]);
}
