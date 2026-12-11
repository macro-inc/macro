use super::*;

#[test]
fn list_is_sorted_and_lowercase() {
    // binary_search only works on a sorted list; a bad edit here would
    // silently misclassify domains.
    let mut sorted = GENERIC_EMAIL_DOMAINS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(GENERIC_EMAIL_DOMAINS, sorted.as_slice());
    for domain in GENERIC_EMAIL_DOMAINS {
        assert_eq!(*domain, domain.to_ascii_lowercase());
    }
}

#[test]
fn matches_generic_providers() {
    assert!(is_generic_email_domain("gmail.com"));
    assert!(is_generic_email_domain("outlook.com"));
    assert!(is_generic_email_domain("yahoo.co.uk"));
}

#[test]
fn matches_regional_isp_and_relay_providers() {
    // Anyone can get an address on these, so none may back a domain team.
    for domain in [
        "outlook.de",
        "hotmail.es",
        "yahoo.co.jp",
        "gmx.at",
        "libero.it",
        "bigpond.com",
        "protonmail.ch",
        "mozmail.com",
        "mailinator.com",
        "yahoo.ne.jp",
        "riseup.net",
    ] {
        assert!(is_generic_email_domain(domain), "{domain}");
    }
}

#[test]
fn allows_company_domains_of_mail_providers() {
    // The providers' own staff domains are companies, not mailboxes.
    assert!(!is_generic_email_domain("google.com"));
    assert!(!is_generic_email_domain("microsoft.com"));
    assert!(!is_generic_email_domain("duckduckgo.com"));
}

#[test]
fn is_case_insensitive() {
    assert!(is_generic_email_domain("Gmail.COM"));
}

#[test]
fn allows_company_domains() {
    assert!(!is_generic_email_domain("macro.com"));
    assert!(!is_generic_email_domain("acme.dev"));
}

#[test]
fn matches_apple_hide_my_email_relay() {
    // Sign in with Apple's "Hide My Email" gives each person a unique
    // address on this one shared domain, so it never identifies a company.
    assert!(is_generic_email_domain("privaterelay.appleid.com"));
    assert!(is_generic_email_domain("PrivateRelay.AppleID.com"));
}
