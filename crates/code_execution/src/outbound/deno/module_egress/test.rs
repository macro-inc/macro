use super::*;

fn rules(blocked: &[&str], macro_addresses: &[&str]) -> Rules {
    Rules {
        policy: ModuleEgressPolicy::new(
            blocked.iter().map(|host| (*host).to_owned()),
            AddressPolicy::PublicOnly,
        ),
        macro_addresses: macro_addresses
            .iter()
            .map(|address| address.parse().unwrap())
            .collect(),
    }
}

fn check(rules: &Rules, url: &str) -> Result<(), Refusal> {
    rules.url(&Url::parse(url).unwrap())
}

/// A blocked host blocks itself and every name under it, however it is
/// written, but not a name that only ends with the same letters.
#[test]
fn a_blocked_host_blocks_its_subdomains_only() {
    let rules = rules(&["macro.com", "Gateway.Example.org."], &[]);
    for refused in [
        "https://macro.com/",
        "https://MACRO.com./x",
        "https://dev-gateway.macro.com/dss",
        "http://a.b.macro.com:8080/",
        "https://gateway.example.org/",
    ] {
        assert_eq!(check(&rules, refused), Err(Refusal::MacroHost), "{refused}");
    }
    for allowed in [
        "https://notmacro.com/",
        "https://macro.com.evil.net/",
        "https://example.org/",
    ] {
        assert_eq!(check(&rules, allowed), Ok(()), "{allowed}");
    }
}

/// An IP literal is judged directly: private and Macro's addresses are
/// refused; so is any scheme but http(s) and a URL with credentials.
#[test]
fn literals_schemes_and_credentials_are_checked() {
    let rules = rules(&[], &["52.44.223.116"]);
    assert_eq!(
        check(&rules, "http://52.44.223.116/"),
        Err(Refusal::MacroHost)
    );
    for private in [
        "http://127.0.0.1:8080/",
        "http://10.0.0.2/",
        "http://169.254.169.254/latest/meta-data",
        "http://[::1]/",
        "http://[::ffff:10.0.0.1]/",
        "http://0.0.0.0/",
    ] {
        assert_eq!(
            check(&rules, private),
            Err(Refusal::PrivateAddress),
            "{private}"
        );
    }
    for invalid in [
        "ftp://example.org/",
        "https://user:pw@example.org/",
        "file:///etc/passwd",
    ] {
        assert_eq!(
            check(&rules, invalid),
            Err(Refusal::InvalidUrl),
            "{invalid}"
        );
    }
    assert_eq!(check(&rules, "https://1.1.1.1/"), Ok(()));
}

/// Macro's hosts come from `macro_service_urls`, so every service host in
/// development and production is blocked without listing it here.
#[test]
fn macro_hosts_cover_every_environment() {
    let policy = ModuleEgressPolicy::macro_hosts().unwrap();
    for host in [
        "macro.com",
        "dev.macro.com",
        "gateway.macro.com",
        "dev-gateway.macro.com",
        "static-file-service.macro.com",
    ] {
        assert!(policy.blocks_name(host), "{host}");
    }
    assert!(!policy.blocks_name("example.org"));
    assert_eq!(policy.addresses, AddressPolicy::PublicOnly);
}
