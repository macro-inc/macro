use macro_user_id::user_id::MacroUserIdStr;

use super::*;

#[test]
fn an_agent_keeps_one_eight_digit_session_and_another_agent_gets_another() {
    let ada = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid").unwrap();
    let bob = MacroUserIdStr::parse_from_str("macro|bob@agents.macro.invalid").unwrap();

    let session = ProxySession::of(&ada);

    assert_eq!(session, ProxySession::of(&ada));
    assert_ne!(session, ProxySession::of(&bob));
    assert_eq!(session.as_str().len(), 8);
    assert!(session.as_str().chars().all(|c| c.is_ascii_hexdigit()));
}

#[test]
fn a_template_fills_session_and_lowercase_country_into_the_username() {
    let pool = ProxyPoolTemplate::parse(
        "http://customer-c1-zone-res-country-{country}-session-{session}:s3cret@gate-a.example:33335",
    )
    .unwrap();

    let upstream = pool
        .fill(&ProxySession("1a2b3c4d".to_owned()), ProxyCountry::De)
        .unwrap();

    assert_eq!(
        upstream,
        ProxyUpstream {
            scheme: ProxyScheme::Http,
            host: "gate-a.example".to_owned(),
            port: 33335,
            username: ProxySecret::new(
                "customer-c1-zone-res-country-de-session-1a2b3c4d".to_owned()
            ),
            password: ProxySecret::new("s3cret".to_owned()),
        }
    );
}

#[test]
fn a_template_can_take_the_uppercase_country() {
    let pool = ProxyPoolTemplate::parse(
        "http://customer-acme-cc-{COUNTRY}-sessid-{session}:pw@gate-b.example:7777",
    )
    .unwrap();

    let upstream = pool
        .fill(&ProxySession("1a2b3c4d".to_owned()), ProxyCountry::Gb)
        .unwrap();

    assert_eq!(
        upstream.username.expose(),
        "customer-acme-cc-GB-sessid-1a2b3c4d"
    );
}

#[test]
fn a_template_can_put_the_session_in_the_password_and_socks5h_is_socks5() {
    let pool = ProxyPoolTemplate::parse(
        "socks5h://acme:pw_country-{country}_session-{session}_lifetime-24h@gate-c.example:32325",
    )
    .unwrap();

    let upstream = pool
        .fill(&ProxySession("1a2b3c4d".to_owned()), ProxyCountry::Us)
        .unwrap();

    assert_eq!(upstream.scheme, ProxyScheme::Socks5);
    assert_eq!(upstream.username.expose(), "acme");
    assert_eq!(
        upstream.password.expose(),
        "pw_country-us_session-1a2b3c4d_lifetime-24h"
    );
}

#[test]
fn percent_encoded_credentials_reach_the_forwarder_decoded() {
    let pool = ProxyPoolTemplate::parse(
        "https://user-{session}-{country}:p%40ss%3Aword@gate.example:8443",
    )
    .unwrap();

    let upstream = pool
        .fill(&ProxySession("1a2b3c4d".to_owned()), ProxyCountry::Us)
        .unwrap();

    assert_eq!(upstream.scheme, ProxyScheme::Https);
    assert_eq!(upstream.password.expose(), "p@ss:word");
}

#[test]
fn a_template_without_a_session_or_in_the_wrong_shape_is_refused() {
    assert_eq!(
        ProxyPoolTemplate::parse("http://user:pw@gate.example:8000"),
        Err(ProxyPoolTemplateError::NoSession)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{session}:pw@gate.example:8000"),
        Err(ProxyPoolTemplateError::NoCountry)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{country}:pw@{session}.gate.example:8000"),
        Err(ProxyPoolTemplateError::Placement)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{country}:pw@gate.example:{session}"),
        Err(ProxyPoolTemplateError::NotUrl)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("ftp://user-{session}-{country}:pw@gate.example:8000"),
        Err(ProxyPoolTemplateError::Scheme)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("socks5://user-{session}-{country}:pw@gate.example"),
        Err(ProxyPoolTemplateError::Shape)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{session}-{country}@gate.example:8000"),
        Err(ProxyPoolTemplateError::Shape)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{session}-{country}:pw@gate.example:8000/path"),
        Err(ProxyPoolTemplateError::Shape)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("gate.example:8000/{session}-{country}"),
        Err(ProxyPoolTemplateError::Scheme)
    );
    assert_eq!(
        ProxyPoolTemplate::parse("http://user-{session}-{country}:pw@:8000"),
        Err(ProxyPoolTemplateError::NotUrl)
    );
}

#[test]
fn debug_never_shows_the_pool_or_its_credentials() {
    let pool = ProxyPoolTemplate::parse("http://user-{session}-{country}:s3cret@gate.example:8000")
        .unwrap();
    let upstream = pool
        .fill(&ProxySession("1a2b3c4d".to_owned()), ProxyCountry::Us)
        .unwrap();

    let printed = format!("{pool:?} {upstream:?}");

    assert!(!printed.contains("s3cret"));
    assert!(!printed.contains("user-"));
}

#[test]
fn residential_bypasses_every_macro_host_the_computer_was_given_once_each() {
    let ada = MacroUserIdStr::parse_from_str("macro|ada@agents.macro.invalid").unwrap();
    let pool =
        ProxyPoolTemplate::parse("http://user-{session}-{country}:pw@gate.example:8000").unwrap();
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

    let network =
        AgentBrowserNetwork::residential(&pool, &ada, ProxyCountry::Jp, &addresses).unwrap();

    let AgentBrowserNetwork::Residential {
        country,
        time_zone,
        locale,
        upstream,
        bypass,
    } = network
    else {
        panic!("expected residential");
    };
    assert_eq!(country, ProxyCountry::Jp);
    assert_eq!(time_zone, "Asia/Tokyo");
    assert_eq!(locale, "ja-JP");
    assert_eq!(
        upstream.username.expose(),
        format!("user-{}-jp", ProxySession::of(&ada).as_str())
    );
    assert_eq!(
        bypass,
        vec![
            "api.macro.com",
            "connection-gateway.macro.com",
            "egress.macro.com",
            "localhost",
        ]
    );
}

#[test]
fn the_setting_is_stored_as_its_country() {
    let residential = BrowserNetwork::Residential {
        country: ProxyCountry::Fr,
    };

    assert_eq!(residential.country(), Some(ProxyCountry::Fr));
    assert_eq!(
        BrowserNetwork::from_country(Some(ProxyCountry::Fr)),
        residential
    );
    assert_eq!(BrowserNetwork::from_country(None), BrowserNetwork::Direct);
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

#[test]
fn the_wire_forms_are_tagged() {
    assert_eq!(
        serde_json::to_value(BrowserNetwork::Residential {
            country: ProxyCountry::Us
        })
        .unwrap(),
        serde_json::json!({"kind": "residential", "country": "US"})
    );
    assert_eq!(
        serde_json::to_value(AgentBrowserNetwork::Direct).unwrap(),
        serde_json::json!({"kind": "direct"})
    );
}
