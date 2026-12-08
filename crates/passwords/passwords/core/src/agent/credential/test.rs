use super::*;

fn parse(value: serde_json::Value) -> Result<CredentialUse, serde_json::Error> {
    serde_json::from_value(value)
}

#[test]
fn hosts_are_one_to_five_lower_cased_names_with_at_most_a_leading_wildcard() {
    let normalized = parse(serde_json::json!({
        "hosts": ["Example.com", "*.example.com", "xn--bcher-kva.test"],
        "scheme": "bearer",
    }))
    .expect("valid hosts");
    let hosts: Vec<&str> = normalized.hosts().iter().map(HostPattern::as_str).collect();
    assert_eq!(
        hosts,
        vec!["example.com", "*.example.com", "xn--bcher-kva.test"]
    );

    let refused: [serde_json::Value; 13] = [
        serde_json::json!([]),
        serde_json::json!([
            "a.example",
            "b.example",
            "c.example",
            "d.example",
            "e.example",
            "f.example"
        ]),
        serde_json::json!(["https://example.com"]),
        serde_json::json!(["example.com:443"]),
        serde_json::json!(["example.com/api"]),
        serde_json::json!(["10.0.0.1"]),
        serde_json::json!(["localhost"]),
        serde_json::json!(["*.com"]),
        serde_json::json!(["api.*.example.com"]),
        serde_json::json!(["*.*.example.com"]),
        serde_json::json!(["-example.com"]),
        serde_json::json!(["exámple.com"]),
        serde_json::json!(["example.com", "EXAMPLE.com"]),
    ];
    for hosts in refused {
        let parsed = parse(serde_json::json!({"hosts": hosts, "scheme": "bearer"}));
        assert!(parsed.is_err(), "{hosts}");
    }
}

#[test]
fn header_schemes_name_a_plain_header_that_neither_routes_nor_belongs_to_macro() {
    for header in ["X-Api-Key", "Authorization", "X-Service-Token"] {
        let parsed = parse(serde_json::json!({
            "hosts": ["example.com"],
            "scheme": {"header": header},
        }))
        .expect("allowed header");
        assert_eq!(
            parsed.scheme(),
            &CredentialScheme::Header(HeaderName::try_from(header.to_owned()).unwrap())
        );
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
        let parsed = parse(serde_json::json!({
            "hosts": ["example.com"],
            "scheme": {"header": header},
        }));
        assert!(parsed.is_err(), "{header}");
    }
}

#[test]
fn a_stored_use_round_trips_in_its_wire_shape() {
    let wire = serde_json::json!({
        "hosts": ["example.com", "*.example.com"],
        "scheme": {"header": "X-Api-Key"},
    });
    let parsed = parse(wire.clone()).expect("valid use");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    let unknown = parse(serde_json::json!({
        "hosts": ["example.com"],
        "scheme": "bearer",
        "value": "not-accepted",
    }));
    assert!(unknown.is_err());
}

#[test]
fn a_fetch_takes_a_field_and_an_optional_use() {
    let with_use: CredentialFetch = serde_json::from_value(serde_json::json!({
        "field": {"kind": "api", "field": "secret"},
        "use": {"hosts": ["example.com"], "scheme": "bearer"},
    }))
    .expect("with use");
    assert_eq!(
        with_use.credential_use.expect("use").scheme(),
        &CredentialScheme::Bearer
    );
    let without_use: CredentialFetch = serde_json::from_value(serde_json::json!({
        "field": {"kind": "login", "field": "password"},
    }))
    .expect("no use");
    assert_eq!(without_use.credential_use, None);
    let named = serde_json::from_value::<CredentialFetch>(serde_json::json!({
        "field": {"kind": "api", "field": "secret"},
        "name": "SERVICE_TOKEN",
    }));
    assert!(named.is_err());
}
