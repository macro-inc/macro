use super::*;

#[test]
fn the_defaults_put_slack_and_hubspot_over_the_connector_and_teams_under_it() {
    let apps: Vec<_> = default_apps()
        .into_iter()
        .map(|app| {
            (
                app.app.as_str().to_owned(),
                app.integration_key,
                app.precedence,
            )
        })
        .collect();

    assert_eq!(
        apps,
        [
            (
                "slack".to_owned(),
                "slack".to_owned(),
                NangoPrecedence::OverConnector
            ),
            (
                "hubspot".to_owned(),
                "hubspot".to_owned(),
                NangoPrecedence::OverConnector
            ),
            (
                "microsoft_teams".to_owned(),
                "microsoft-teams".to_owned(),
                NangoPrecedence::UnderConnector
            ),
        ]
    );
}

#[test]
fn nango_apps_parse_from_json() {
    let apps = parse_apps(
        r#"{"box": {"integration_key": "box", "api_base": "https://api.box.com", "precedence": "under_connector"}}"#,
    )
    .unwrap();

    assert_eq!(
        apps,
        [NangoAppSettings {
            app: ConnectorId::parse("box").unwrap(),
            integration_key: "box".to_owned(),
            api_base: Url::parse("https://api.box.com").unwrap(),
            precedence: NangoPrecedence::UnderConnector,
        }]
    );
}

#[test]
fn malformed_nango_apps_are_an_error() {
    for json in [
        "not json",
        r#"{"Box!": {"integration_key": "box", "api_base": "https://api.box.com", "precedence": "under_connector"}}"#,
        r#"{"box": {"integration_key": "box", "api_base": "https://api.box.com", "precedence": "sideways"}}"#,
        r#"{"box": {"integration_key": "box", "api_base": "not a url", "precedence": "over_connector"}}"#,
        r#"{"box": {"integration_key": "box", "precedence": "over_connector"}}"#,
    ] {
        assert!(parse_apps(json).is_err(), "{json}");
    }
}

#[test]
fn an_app_needs_an_https_api_base_and_a_plain_integration_key() {
    let settings = |key: &str, base: &str| NangoAppSettings {
        app: ConnectorId::parse("box").unwrap(),
        integration_key: key.to_owned(),
        api_base: Url::parse(base).unwrap(),
        precedence: NangoPrecedence::UnderConnector,
    };

    assert!(NangoApp::new(&settings("box", "https://api.box.com"), "Box".to_owned()).is_ok());
    assert!(NangoApp::new(&settings("box", "http://api.box.com"), "Box".to_owned()).is_err());
    assert!(
        NangoApp::new(
            &settings("box key", "https://api.box.com"),
            "Box".to_owned()
        )
        .is_err()
    );
    for id in ["a/b", "a?b", "a#b", "a%2Fb", "a b"] {
        assert!(NangoConnectionId::parse(id).is_err(), "{id}");
    }
    assert!(NangoConnectionId::parse("8b6c-41d2_x.y").is_ok());
    assert!(NangoConnectionId::parse("").is_err());
}

#[test]
fn tokens_are_never_printed() {
    let session = AgentSession {
        session_id: "s1".to_owned(),
        session_token: "secret-session-token".to_owned(),
        mcp_url: Url::parse("https://api.nango.dev/session/s1/mcp").unwrap(),
        expires_at: Utc::now(),
    };

    assert!(!format!("{session:?}").contains("secret-session-token"));
}
