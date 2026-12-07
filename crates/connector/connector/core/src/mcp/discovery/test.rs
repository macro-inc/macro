use super::*;

fn headers(cache_control: &[&str]) -> http::HeaderMap {
    let mut h = http::HeaderMap::new();
    for v in cache_control {
        h.append(http::header::CACHE_CONTROL, v.parse().unwrap());
    }
    h
}

#[test]
fn cache_lifetimes_are_clamped() {
    assert_eq!(ttl(&headers(&[])), DEFAULT_TTL_SECS);
    assert_eq!(ttl(&headers(&["public, max-age=600"])), 600);
    assert_eq!(ttl(&headers(&["max-age=5"])), MIN_TTL_SECS);
    assert_eq!(ttl(&headers(&["max-age=99999999"])), MAX_TTL_SECS);
    assert_eq!(ttl(&headers(&["max-age=600", "no-store"])), MIN_TTL_SECS);
}

#[test]
fn well_known_urls_in_the_mcp_order() {
    let strs = |v: Vec<Url>| v.into_iter().map(String::from).collect::<Vec<_>>();
    let server = Url::parse("https://mcp.example.com/mcp").unwrap();
    assert_eq!(
        strs(well_known(&server, RESOURCE_SUFFIX, false)),
        [
            "https://mcp.example.com/.well-known/oauth-protected-resource/mcp",
            "https://mcp.example.com/.well-known/oauth-protected-resource",
        ]
    );
    let issuer = Url::parse("https://auth.example.com/tenant1").unwrap();
    let mut both = well_known(&issuer, OAUTH_AS_SUFFIX, false);
    both.extend(well_known(&issuer, OPENID_SUFFIX, true));
    assert_eq!(
        strs(both),
        [
            "https://auth.example.com/.well-known/oauth-authorization-server/tenant1",
            "https://auth.example.com/.well-known/openid-configuration/tenant1",
            "https://auth.example.com/tenant1/.well-known/openid-configuration",
        ]
    );
    let root = Url::parse("https://auth.example.com").unwrap();
    assert_eq!(
        strs(well_known(&root, OPENID_SUFFIX, true)),
        ["https://auth.example.com/.well-known/openid-configuration"]
    );
}

#[test]
fn a_resource_covers_its_server_or_a_parent_on_the_same_origin() {
    let server = Url::parse("https://mcp.example.com/a/mcp").unwrap();
    let covers_str = |r: &str| covers(&Url::parse(r).unwrap(), &server);
    assert!(covers_str("https://mcp.example.com/a/mcp"));
    assert!(covers_str("https://mcp.example.com/a/mcp/"));
    assert!(covers_str("https://mcp.example.com/a"));
    assert!(covers_str("https://mcp.example.com"));
    assert!(!covers_str("https://mcp.example.com/a/mc"));
    assert!(!covers_str("https://mcp.example.com/b"));
    assert!(!covers_str("https://other.example.com/a/mcp"));
    assert!(!covers_str("https://mcp.example.com:8443/a/mcp"));
}

#[test]
fn authorization_server_endpoints_must_be_https() {
    let raw = |token: &str| RawAuthServer {
        issuer: Some("https://auth.example.com".into()),
        authorization_endpoint: Some("https://auth.example.com/authorize".into()),
        token_endpoint: Some(token.into()),
        registration_endpoint: None,
        revocation_endpoint: None,
        scopes_supported: Vec::new(),
        response_types_supported: None,
        code_challenge_methods_supported: Some(vec!["S256".into()]),
        token_endpoint_auth_methods_supported: None,
        client_id_metadata_document_supported: false,
        authorization_response_iss_parameter_supported: false,
    };
    let ok = check_auth_server(
        "https://auth.example.com",
        raw("https://auth.example.com/token"),
    )
    .unwrap();
    assert_eq!(ok.token_endpoint_auth_methods, ["client_secret_basic"]);
    assert!(
        check_auth_server(
            "https://auth.example.com",
            raw("http://auth.example.com/token")
        )
        .is_err()
    );
    assert!(
        check_auth_server(
            "https://auth.example.com/",
            raw("https://auth.example.com/token")
        )
        .is_err(),
        "the issuer is compared as a string"
    );
}
