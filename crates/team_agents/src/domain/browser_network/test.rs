use super::*;

#[test]
fn the_browser_bypasses_every_macro_host_the_computer_was_given_once_each() {
    let addresses = vec![
        ("MACRO_GATEWAY", "https://api.macro.com".to_owned()),
        (
            "OVERRIDE_AGENT_HARNESS_EGRESS_URL",
            "https://egress.macro.com".to_owned(),
        ),
        (
            "ANTHROPIC_BASE_URL",
            "https://egress.macro.com/brain/anthropic".to_owned(),
        ),
        (
            "OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL",
            "wss://connection-gateway.macro.com".to_owned(),
        ),
        (
            "OVERRIDE_APP_SERVICE_URL",
            "http://localhost:3000".to_owned(),
        ),
        ("OTEL_DEPLOYMENT_ENVIRONMENT", "prod".to_owned()),
    ];

    assert_eq!(
        bypass_hosts(&addresses),
        vec![
            "api.macro.com",
            "connection-gateway.macro.com",
            "egress.macro.com",
            "localhost",
        ]
    );
}

#[test]
fn debug_never_shows_a_proxys_credentials() {
    let upstream = ProxyUpstream {
        scheme: ProxyScheme::Http,
        host: "gate.example".parse().unwrap(),
        port: std::num::NonZeroU16::new(8000).unwrap(),
        username: ProxySecret::new("pool-user".to_owned()),
        password: ProxySecret::new("s3cret".to_owned()),
    };

    let printed = format!("{upstream:?}");

    assert!(!printed.contains("s3cret"));
    assert!(!printed.contains("pool-user"));
    assert!(!printed.contains("gate.example"));
}

#[test]
fn a_teammate_exits_in_the_united_states_until_an_admin_picks_another_country() {
    assert_eq!(ProxyCountry::default(), ProxyCountry::US);
    assert_eq!("FR".parse::<ProxyCountry>(), Ok(ProxyCountry::FR));
    assert_eq!(
        "ZW".parse::<ProxyCountry>(),
        Err(ProxyCountryError::Unsupported(CountryCode::ZWE))
    );
    assert_eq!(
        "us".parse::<ProxyCountry>(),
        Err(ProxyCountryError::NotACountry)
    );
}

#[test]
fn a_country_is_its_alpha_2_code_on_the_wire_and_the_browser_takes_its_place() {
    for country in ProxyCountry::ALL {
        let code = country.to_string();
        assert_eq!(code.parse::<ProxyCountry>(), Ok(country));
        assert_eq!(
            serde_json::to_value(country).unwrap(),
            serde_json::json!(code)
        );
        assert!(country.locale().ends_with(&format!("-{code}")), "{code}");
    }

    let network = serde_json::to_value(ProxyCountry::IN.time_zone()).unwrap();
    assert_eq!(network, serde_json::json!("Asia/Kolkata"));
    assert_eq!(ProxyCountry::JP.locale(), "ja-JP");
}

#[test]
fn a_host_has_one_spelling_and_nothing_else_is_a_host() {
    assert_eq!(
        "Gate.Example.COM"
            .parse::<Host>()
            .map(|host| host.to_string()),
        Ok("gate.example.com".to_owned())
    );
    assert_eq!(
        "203.0.113.10".parse::<Host>().map(|host| host.to_string()),
        Ok("203.0.113.10".to_owned())
    );
    for not_a_host in [
        "",
        "gate example",
        "203.0.113.999",
        "[2001:db8::1]",
        "gate/x",
    ] {
        assert_eq!(not_a_host.parse::<Host>(), Err(InvalidHost), "{not_a_host}");
    }
}
