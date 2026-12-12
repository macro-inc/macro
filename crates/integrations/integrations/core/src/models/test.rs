use super::*;

#[test]
fn server_url_spellings_of_one_server_are_equal() {
    let typed = ServerUrl::parse(" https://MCP.Example.com/mcp/ ").unwrap();
    let stored = ServerUrl::parse("https://mcp.example.com/mcp").unwrap();

    assert_eq!(typed, stored);
    assert_eq!(typed.as_str(), "https://mcp.example.com/mcp");
}

#[test]
fn server_url_path_still_tells_servers_apart() {
    assert_ne!(
        ServerUrl::parse("https://mcp.example.com/mcp").unwrap(),
        ServerUrl::parse("https://mcp.example.com/sse").unwrap()
    );
}

#[test]
fn server_url_refuses_what_is_not_http() {
    assert!(ServerUrl::parse("ftp://mcp.example.com").is_err());
    assert!(ServerUrl::parse("mcp.example.com/mcp").is_err());
    assert!(ServerUrl::parse("").is_err());
}

#[test]
fn connector_id_refuses_rather_than_repairs() {
    assert!(ConnectorId::parse("Alpha").is_err());
    assert!(ConnectorId::parse("alpha/../beta").is_err());
    assert!(ConnectorId::parse("").is_err());
    assert_eq!(
        ConnectorId::parse("alpha_sheets").unwrap().as_str(),
        "alpha_sheets"
    );
}

#[test]
fn legacy_product_ids_read_as_their_integration() {
    for (product, integration) in LEGACY_PRODUCTS {
        let id = ConnectorId::from_legacy(product).unwrap();
        assert_eq!(id.as_str(), integration);
        assert!(!id.is_legacy_product());
        assert!(ConnectorId::parse(product).unwrap().is_legacy_product());
        assert_eq!(integration_slug(product), integration);
    }
    assert_eq!(
        ConnectorId::from_legacy("google").unwrap().as_str(),
        "google"
    );
    assert_eq!(
        ConnectorId::from_legacy("linear").unwrap().as_str(),
        "linear"
    );
    assert_eq!(integration_slug("microsoft_teams"), "microsoft_teams");
    assert!(ConnectorId::from_legacy("Google").is_err());
}

#[test]
fn upstream_debug_hides_the_bearer() {
    let upstream = Upstream::new(
        Url::parse("https://mcp.example.com/mcp").unwrap(),
        Some("secret-token".to_owned()),
        http::HeaderMap::new(),
        crate::served::ServedBy::new(
            crate::source::SourceId::new("alpha"),
            crate::serving::SourceAppId::parse("mcp.example.com").unwrap(),
            crate::served::ConnectionRef::new("ref"),
        ),
    );

    assert!(!format!("{upstream:?}").contains("secret-token"));
}

#[test]
fn api_response_reads_retry_after_in_seconds() {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::RETRY_AFTER,
        http::HeaderValue::from_static("30"),
    );
    let response = ApiResponse {
        status: http::StatusCode::TOO_MANY_REQUESTS,
        headers,
        body: String::new(),
    };

    assert_eq!(
        response.retry_after(),
        Some(std::time::Duration::from_secs(30))
    );
}

#[test]
fn api_response_reads_retry_after_in_every_http_date_form() {
    // RFC 9110 section 5.6.7: recipients accept the preferred IMF-fixdate and
    // both obsolete forms, RFC 850 and asctime.
    let now = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_684_852_921);
    for date in [
        "Tue, 23 May 2023 14:42:03 GMT",
        "Tuesday, 23-May-23 14:42:03 GMT",
        "Tue May 23 14:42:03 2023",
    ] {
        let mut headers = http::HeaderMap::new();
        headers.insert(
            http::header::RETRY_AFTER,
            http::HeaderValue::from_static(date),
        );
        let response = ApiResponse {
            status: http::StatusCode::TOO_MANY_REQUESTS,
            headers,
            body: String::new(),
        };

        assert_eq!(
            response.retry_after_from(now),
            Some(std::time::Duration::from_secs(2)),
            "{date}"
        );
    }
}

#[test]
fn api_response_reads_retry_after_as_an_http_date() {
    let mut headers = http::HeaderMap::new();
    headers.insert(
        http::header::RETRY_AFTER,
        http::HeaderValue::from_static("Tue, 23 May 2023 14:42:03 GMT"),
    );
    let response = ApiResponse {
        status: http::StatusCode::TOO_MANY_REQUESTS,
        headers,
        body: String::new(),
    };
    let now = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_684_852_921);

    assert_eq!(
        response.retry_after_from(now),
        Some(std::time::Duration::from_secs(2))
    );
    assert_eq!(
        response.retry_after_from(now + std::time::Duration::from_secs(10)),
        Some(std::time::Duration::ZERO)
    );
}

#[test]
fn an_integrations_display_name_is_its_slug_in_words() {
    let name = |slug: &str| ConnectorId::parse(slug).unwrap().display_name();

    assert_eq!(name("alpha"), "Alpha");
    assert_eq!(name("alpha_sheets"), "Alpha Sheets");
    assert_eq!(name("beta-mcp"), "Beta Mcp");
}

#[test]
fn an_integration_id_is_kept_as_written() {
    assert_eq!(ConnectorId::parse("alpha_v2").unwrap().as_str(), "alpha_v2");
}

#[test]
fn static_server_auth_strips_bearer_prefix_and_redacts_debug() {
    let auth = StaticServerAuth::new("  Bearer   sk_test_12345  ", None).unwrap();
    assert_eq!(auth.api_key(), "sk_test_12345");
    assert_eq!(auth.header_name(), None);
    assert_eq!(auth.metadata(), ServerAuth::ApiKey { header_name: None });
    assert!(!format!("{auth:?}").contains("sk_test_12345"));

    // Lowercase prefix and Authorization header normalize to default Bearer.
    let lower = StaticServerAuth::new("bearer sk_lower", Some("Authorization")).unwrap();
    assert_eq!(lower.api_key(), "sk_lower");
    assert_eq!(lower.header_name(), None);

    // Tokens that merely begin with "bearer" without a space are kept intact.
    let intact = StaticServerAuth::new("bearer_token_value", None).unwrap();
    assert_eq!(intact.api_key(), "bearer_token_value");
}

#[test]
fn static_server_auth_accepts_custom_header_and_normalizes_name() {
    let auth = StaticServerAuth::new("key-abc", Some(" X-API-Key ")).unwrap();
    assert_eq!(auth.api_key(), "key-abc");
    assert_eq!(auth.header_name(), Some("x-api-key"));
    assert_eq!(
        auth.metadata(),
        ServerAuth::ApiKey {
            header_name: Some("x-api-key".to_owned()),
        }
    );
}

#[test]
fn static_server_auth_rejects_injection_empty_and_forbidden_headers() {
    assert_eq!(
        StaticServerAuth::new("", None),
        Err(InvalidServerAuth::EmptyApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("Bearer   ", None),
        Err(InvalidServerAuth::EmptyApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123\r\nX-Injected: evil", None),
        Err(InvalidServerAuth::InvalidApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123\n", None),
        Err(InvalidServerAuth::InvalidApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123\0", None),
        Err(InvalidServerAuth::InvalidApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("sk_with space", None),
        Err(InvalidServerAuth::InvalidApiKey)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123", Some("X-Bad\r\nHeader")),
        Err(InvalidServerAuth::InvalidHeaderName)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123", Some("Bad Header")),
        Err(InvalidServerAuth::InvalidHeaderName)
    );
    assert_eq!(
        StaticServerAuth::new("sk_123", Some("Host")),
        Err(InvalidServerAuth::ForbiddenHeaderName("host".to_owned()))
    );
    assert_eq!(
        StaticServerAuth::new("sk_123", Some("Mcp-Session-Id")),
        Err(InvalidServerAuth::ForbiddenHeaderName(
            "mcp-session-id".to_owned()
        ))
    );
}
