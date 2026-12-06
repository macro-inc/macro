use super::*;

#[test]
fn rfc3339_matches_the_epoch_math() {
    assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
    assert_eq!(rfc3339(crate::T0), "2026-12-06T00:00:00Z");
    assert_eq!(rfc3339(crate::T0 + 3600 + 61), "2026-12-06T01:01:01Z");
    assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
}

#[test]
fn private_hosts_are_recognised() {
    for private in [
        "https://127.0.0.1/",
        "https://10.1.2.3/",
        "https://172.16.0.1/",
        "https://192.168.0.1/",
        "https://169.254.169.254/",
        "https://100.64.0.1/",
        "https://0.0.0.0/",
        "https://[::1]/",
        "https://[fd00::1]/",
        "https://[fe80::1]/",
        "https://[::ffff:10.0.0.1]/",
        "https://localhost/",
        "https://metadata.google.internal/",
        "https://printer.local/",
    ] {
        let url = Url::parse(private).unwrap();
        assert!(private_host(&url.host().unwrap()), "{private}");
    }
    for public in ["https://api.notion.com/", "https://8.8.8.8/"] {
        let url = Url::parse(public).unwrap();
        assert!(!private_host(&url.host().unwrap()), "{public}");
    }
}

#[test]
fn repeated_parameters_are_refused() {
    assert!(pairs(b"a=1&b=2").is_ok());
    assert!(pairs(b"a=1&a=2").is_err());
}

#[test]
fn pkce_matches_rfc_7636_appendix_b() {
    assert_eq!(
        s256("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    assert!(pkce_shaped("E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"));
    assert!(!pkce_shaped("short"));
}
