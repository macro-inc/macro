use super::*;

#[test]
fn a_domain_is_normalized_and_anything_but_a_host_name_is_refused() {
    let parsed = |value: &str| ExpectedDomain::parse(value).map(|domain| domain.0).ok();

    assert_eq!(parsed(" WWW.Example.COM. "), Some("example.com".to_owned()));
    assert_eq!(parsed(".tm.example.com"), Some("tm.example.com".to_owned()));
    assert_eq!(parsed("example"), None, "one label would match a whole TLD");
    assert_eq!(parsed("example.com/signup"), None);
    assert_eq!(parsed("noreply@example.com"), None);
    assert_eq!(parsed("-bad.example.com"), None);
    assert_eq!(parsed("a..example.com"), None);
    assert_eq!(parsed(""), None);
}

#[test]
fn a_domain_sends_its_own_and_its_subdomains_mail_only() {
    let domain = ExpectedDomain::parse("example.test").unwrap();

    assert!(domain.sends("noreply@example.test"));
    assert!(domain.sends("noreply@TM.Example.test"));
    assert!(!domain.sends("noreply@badexample.test"));
    assert!(!domain.sends("noreply@example.test.evil.test"));
    assert!(!domain.sends("example.test"));
}
