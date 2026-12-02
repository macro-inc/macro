use super::*;

fn bearer(hosts: &[&str]) -> CredentialUse {
    CredentialUse {
        hosts: hosts.iter().map(|host| (*host).to_owned()).collect(),
        scheme: CredentialScheme::Bearer,
    }
}

#[test]
fn hosts_are_one_to_five_lower_cased_names_with_at_most_a_leading_wildcard() {
    let normalized = bearer(&["Slack.com", "*.slack.com", "xn--bcher-kva.example"])
        .validated()
        .expect("valid hosts");
    assert_eq!(
        normalized.hosts,
        vec!["slack.com", "*.slack.com", "xn--bcher-kva.example"]
    );

    let refused: [&[&str]; 13] = [
        &[],
        &[
            "a.example",
            "b.example",
            "c.example",
            "d.example",
            "e.example",
            "f.example",
        ],
        &["https://slack.com"],
        &["slack.com:443"],
        &["slack.com/api"],
        &["10.0.0.1"],
        &["localhost"],
        &["*.com"],
        &["api.*.slack.com"],
        &["*.*.slack.com"],
        &["-slack.com"],
        &["sláck.com"],
        &["slack.com", "SLACK.com"],
    ];
    for hosts in refused {
        assert!(
            matches!(bearer(hosts).validated(), Err(AgentError::Invalid)),
            "{hosts:?}"
        );
    }
}

#[test]
fn header_schemes_name_a_plain_header_that_neither_routes_nor_belongs_to_macro() {
    for header in ["X-Api-Key", "Authorization", "X-Slack-Token"] {
        let header_use = CredentialUse {
            hosts: vec!["slack.com".into()],
            scheme: CredentialScheme::Header(header.into()),
        };
        assert!(header_use.validated().is_ok(), "{header}");
    }
    for header in [
        "",
        "Host",
        "content-length",
        "Cookie",
        "Proxy-Authorization",
        "X-Forwarded-For",
        "X-Macro-Credential-Delivery",
        "Sec-Fetch-Site",
        "X Api Key",
        "X-Api-Key:",
    ] {
        let header_use = CredentialUse {
            hosts: vec!["slack.com".into()],
            scheme: CredentialScheme::Header(header.into()),
        };
        assert!(
            matches!(header_use.validated(), Err(AgentError::Invalid)),
            "{header}"
        );
    }
}

#[test]
fn the_wire_scheme_is_bearer_or_one_named_header() {
    let fetch: CredentialFetch = serde_json::from_value(serde_json::json!({
        "field": {"kind": "api", "field": "secret"},
        "use": {"hosts": ["slack.com"], "scheme": "bearer"},
    }))
    .expect("bearer");
    assert_eq!(
        fetch.credential_use.expect("use").scheme,
        CredentialScheme::Bearer
    );
    let header: CredentialUse = serde_json::from_value(serde_json::json!({
        "hosts": ["slack.com"],
        "scheme": {"header": "X-Api-Key"},
    }))
    .expect("header");
    assert_eq!(header.scheme, CredentialScheme::Header("X-Api-Key".into()));
    let without_use: CredentialFetch = serde_json::from_value(serde_json::json!({
        "field": {"kind": "login", "field": "password"},
    }))
    .expect("no use");
    assert_eq!(without_use.credential_use, None);
    let unknown = serde_json::from_value::<CredentialFetch>(serde_json::json!({
        "field": {"kind": "api", "field": "secret"},
        "name": "SLACK_BOT_TOKEN",
    }));
    assert!(unknown.is_err());
}
