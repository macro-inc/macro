use super::*;

/// RFC 6238 Appendix B, SHA1: the secret is ASCII "12345678901234567890".
const RFC_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

#[test]
fn matches_the_rfc_6238_vectors() {
    let totp = Totp::from_base32(RFC_SECRET).unwrap();
    for (time, code) in [
        (59, "287082"),
        (1_111_111_109, "081804"),
        (1_111_111_111, "050471"),
        (1_234_567_890, "005924"),
        (2_000_000_000, "279037"),
        (20_000_000_000, "353130"),
    ] {
        assert_eq!(totp.code_at(time), code, "{time}");
    }
}

#[test]
fn verifies_one_step_either_side_and_no_further() {
    let totp = Totp::from_base32(RFC_SECRET).unwrap();
    let now = 1_234_567_890;
    assert!(totp.verify(&totp.code_at(now), now));
    assert!(totp.verify(&totp.code_at(now - 30), now));
    assert!(totp.verify(&totp.code_at(now + 30), now));
    assert!(!totp.verify(&totp.code_at(now - 90), now));
    assert!(!totp.verify(&totp.code_at(now + 90), now));
    assert!(!totp.verify("", now));
    assert!(!totp.verify("12345", now));
    assert!(!totp.verify("abcdef", now));
    assert!(!totp.verify(&format!("{}0", totp.code_at(now)), now));
}

#[test]
fn reads_base32_as_apps_write_it() {
    let lower = Totp::from_base32("gezd gnbv gy3t qojq gezd gnbv gy3t qojq").unwrap();
    assert_eq!(lower.code_at(59), "287082");
    assert!(Totp::from_base32("GEZDGNBVGY3TQOJQ1").is_err());
    assert!(Totp::from_base32("GEZDGNBV").is_err());
    assert!(Totp::from_base32("").is_err());
}

#[test]
fn generates_a_readable_160_bit_secret() {
    let text = Totp::generate_base32();
    assert_eq!(text.len(), 32);
    let totp = Totp::from_base32(&text).unwrap();
    assert_eq!(totp.secret.len(), 20);
    assert_ne!(*Totp::generate_base32(), *text);
    assert_eq!(format!("{totp:?}"), "Totp(..)");
}
