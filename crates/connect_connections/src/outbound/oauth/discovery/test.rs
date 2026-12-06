use super::*;

fn url(value: &str) -> Url {
    Url::parse(value).unwrap()
}

fn paths(urls: Vec<Url>) -> Vec<String> {
    urls.into_iter().map(|url| url.path().to_owned()).collect()
}

#[test]
fn a_server_with_a_path_tries_path_insertion_then_oidc_then_the_bare_document() {
    assert_eq!(
        paths(discovery_urls(&url("https://vendor.example/mcp/"))),
        [
            "/.well-known/oauth-authorization-server/mcp",
            "/.well-known/openid-configuration/mcp",
            "/mcp/.well-known/openid-configuration",
            "/.well-known/oauth-authorization-server",
        ]
    );
    assert_eq!(
        paths(discovery_urls(&url("https://vendor.example"))),
        [
            "/.well-known/oauth-authorization-server",
            "/.well-known/openid-configuration",
        ]
    );
}

#[test]
fn protected_resource_paths_insert_append_then_fall_back() {
    assert_eq!(
        well_known_paths("/mcp", "oauth-protected-resource"),
        [
            "/.well-known/oauth-protected-resource/mcp",
            "/mcp/.well-known/oauth-protected-resource",
            "/.well-known/oauth-protected-resource",
        ]
    );
    assert_eq!(
        well_known_paths("/", "oauth-protected-resource"),
        ["/.well-known/oauth-protected-resource"]
    );
}

#[test]
fn a_challenge_points_only_at_the_servers_own_origin() {
    let base = url("https://vendor.example/mcp");
    assert_eq!(
        challenge_resource_metadata(
            r#"Bearer error="invalid_token", resource_metadata="https://vendor.example/.well-known/oauth-protected-resource""#,
            &base,
        ),
        Some(url(
            "https://vendor.example/.well-known/oauth-protected-resource"
        ))
    );
    assert_eq!(
        challenge_resource_metadata(
            r#"Bearer resource_metadata="https://evil.example/x", resource_metadata=/prm"#,
            &base,
        ),
        Some(url("https://vendor.example/prm"))
    );
    assert_eq!(
        challenge_resource_metadata(
            r#"Bearer resource_metadata="http://169.254.169.254/""#,
            &base
        ),
        None
    );
    assert_eq!(challenge_resource_metadata("Bearer", &base), None);
}

#[test]
fn authorization_servers_on_internal_addresses_are_refused_unless_both_are_loopback() {
    let public = url("https://vendor.example/mcp");
    for refused in [
        "http://127.0.0.1/",
        "http://localhost/",
        "http://10.0.0.1/",
        "http://192.168.1.1/",
        "http://169.254.169.254/",
        "http://metadata.google.internal/",
        "http://100.64.0.1/",
        "http://[::ffff:10.0.0.1]/",
        "http://[fd00::1]/",
        "http://[fe80::1]/",
        "http://[::1]:6379/",
        "ftp://auth.example/",
    ] {
        assert!(
            !is_allowed_authorization_server_url(&public, &url(refused)),
            "{refused}"
        );
    }
    assert!(is_allowed_authorization_server_url(
        &public,
        &url("https://auth.example/")
    ));
    let local = url("http://127.0.0.1:8080/mcp");
    assert!(is_allowed_authorization_server_url(
        &local,
        &url("http://localhost:9000/")
    ));
    assert!(!is_allowed_authorization_server_url(
        &local,
        &url("http://10.0.0.1/")
    ));
}

#[test]
fn a_root_resource_covers_its_origins_paths() {
    assert!(resource_identifiers_match(
        "https://v.example/mcp",
        "https://v.example/mcp"
    ));
    assert!(resource_identifiers_match(
        "https://v.example/mcp",
        "https://v.example/"
    ));
    assert!(resource_identifiers_match(
        "https://v.example/",
        "https://v.example"
    ));
    assert!(!resource_identifiers_match(
        "https://v.example/mcp",
        "https://v.example/other"
    ));
    assert!(!resource_identifiers_match(
        "https://v.example/mcp",
        "https://w.example/"
    ));
}
