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
        host: "gate.example".to_owned(),
        port: 8000,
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
    assert_eq!(ProxyCountry::default(), ProxyCountry::Us);
    assert_eq!("FR".parse::<ProxyCountry>(), Ok(ProxyCountry::Fr));
}

#[test]
fn every_country_has_a_valid_looking_time_zone_and_a_locale_of_its_own_region() {
    use strum::IntoEnumIterator;

    for country in ProxyCountry::iter() {
        assert!(country.time_zone().contains('/'), "{country}");
        assert!(
            country.locale().ends_with(&format!("-{country}")),
            "{country}"
        );
    }
}
