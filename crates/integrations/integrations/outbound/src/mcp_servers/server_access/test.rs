use super::*;
use crate::guarded_http::{AddressPolicy, McpHttp};
use crate::mcp_servers::memory_store::MemoryStore;
use crate::mcp_servers::models::MacroUserIdStr;
use macro_user_id::cowlike::CowLike;
use rmcp::transport::auth::OAuthTokenResponse;

/// A store nothing here should ever reach: every case below is answered
/// from the record alone.
struct UntouchedStore;

impl McpServerStore for UntouchedStore {
    type Err = anyhow::Error;

    async fn save(&self, _record: &McpServerRecord) -> Result<(), Self::Err> {
        unreachable!("a fresh or absent grant is never persisted")
    }

    async fn load(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _server_url: &str,
    ) -> Result<Option<McpServerRecord>, Self::Err> {
        unreachable!()
    }

    async fn delete(
        &self,
        _user_id: &MacroUserIdStr<'static>,
        _server_url: &str,
    ) -> Result<(), Self::Err> {
        unreachable!()
    }

    async fn list(
        &self,
        _user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<McpServerRecord>, Self::Err> {
        unreachable!()
    }
}

fn record(credentials: Option<StoredCredentials>) -> McpServerRecord {
    McpServerRecord {
        icon_url: None,
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
        url: "https://mcp.example.com/mcp".to_owned(),
        server_name: "Example".to_owned(),
        credentials,
        static_auth: None,
        enabled: true,
    }
}

fn token(access_token: &str, expires_in: Option<u64>) -> OAuthTokenResponse {
    let mut response = serde_json::json!({
        "access_token": access_token,
        "token_type": "bearer",
    });
    if let Some(expires_in) = expires_in {
        response["expires_in"] = expires_in.into();
    }
    serde_json::from_value(response).expect("a token response")
}

fn credentials(token: Option<OAuthTokenResponse>, received_at: Option<u64>) -> StoredCredentials {
    StoredCredentials::new("client-id".to_owned(), token, Vec::new(), received_at)
}

#[test]
fn a_token_with_time_left_is_handed_out() {
    let stored = credentials(Some(token("live", Some(3600))), Some(1_000));
    assert_eq!(
        unexpired_access_token(&stored, 1_000 + 3600 - REFRESH_BUFFER_SECS),
        Some("live".to_owned())
    );
}

#[test]
fn a_token_inside_the_refresh_buffer_is_not() {
    let stored = credentials(Some(token("stale", Some(3600))), Some(1_000));
    assert_eq!(
        unexpired_access_token(&stored, 1_000 + 3600 - REFRESH_BUFFER_SECS + 1),
        None
    );
    assert_eq!(unexpired_access_token(&stored, 1_000 + 7200), None);
}

/// Credentials stored before expiry was tracked carry no `expires_in` or
/// `token_received_at`; there is nothing to compare, so the token stands.
#[test]
fn a_token_of_unknown_expiry_is_handed_out() {
    let no_expiry = credentials(Some(token("eternal", None)), Some(1_000));
    assert_eq!(
        unexpired_access_token(&no_expiry, u64::MAX),
        Some("eternal".to_owned())
    );
    let no_receipt = credentials(Some(token("undated", Some(60))), None);
    assert_eq!(
        unexpired_access_token(&no_receipt, u64::MAX),
        Some("undated".to_owned())
    );
}

#[test]
fn no_token_response_yields_nothing() {
    assert_eq!(unexpired_access_token(&credentials(None, Some(1)), 1), None);
}

#[tokio::test]
async fn a_server_added_without_an_account_is_anonymous() {
    let access = server_access(
        &record(None),
        &by(),
        &local_http(),
        Arc::new(UntouchedStore),
    )
    .await
    .unwrap();
    assert_eq!(access, ServerAccess::Anonymous);
}

#[tokio::test]
async fn an_authorization_that_never_finished_requires_one() {
    let access = server_access(
        &record(Some(credentials(None, Some(1)))),
        &by(),
        &local_http(),
        Arc::new(UntouchedStore),
    )
    .await
    .unwrap();
    assert_eq!(access, ServerAccess::AuthorizationRequired);
}

/// A live token comes straight off the record: no discovery, no refresh,
/// nothing written.
#[tokio::test]
async fn a_live_token_is_returned_without_touching_the_network() {
    let now = now_epoch_secs();
    let access = server_access(
        &record(Some(credentials(
            Some(token("live", Some(3600))),
            Some(now),
        ))),
        &by(),
        &local_http(),
        Arc::new(UntouchedStore),
    )
    .await
    .unwrap();
    assert_eq!(access, ServerAccess::Bearer("live".to_owned()));
}

#[test]
fn debug_redacts_the_bearer() {
    assert_eq!(
        format!("{:?}", ServerAccess::Bearer("secret".to_owned())),
        "Bearer([REDACTED])"
    );
}

fn local_http() -> McpHttp {
    McpHttp::new(AddressPolicy::AnyAddress).unwrap()
}

fn by() -> ServedBy {
    ServedBy::new(
        integrations_core::source::SourceId::new("native"),
        crate::served_app("mcp.example.com"),
        integrations_core::served::ConnectionRef::of_user_server(
            &record(None).user_id,
            "https://mcp.example.com/mcp",
        ),
    )
}

fn refreshable(access_token: &str, refresh_token: &str, expires_in: u64) -> OAuthTokenResponse {
    let mut token = token(access_token, Some(expires_in));
    token.set_refresh_token(Some(oauth2::RefreshToken::new(refresh_token.to_owned())));
    token
}

/// A grant whose access token expired an hour ago, issued to `client_id`
/// with refresh token `refresh_token`.
fn expired_grant(client_id: &str, refresh_token: &str) -> StoredCredentials {
    StoredCredentials::new(
        client_id.to_owned(),
        Some(refreshable("expired", refresh_token, 3600)),
        Vec::new(),
        Some(now_epoch_secs() - 7200),
    )
}

fn stored_refresh_token(store: &MemoryStore) -> Option<String> {
    store.rows()[0]
        .credentials
        .as_ref()?
        .token_response
        .as_ref()?
        .refresh_token()
        .map(|refresh| refresh.secret().clone())
}

#[test]
fn the_oauth_error_code_is_read_from_the_refresh_failure() {
    let code = |message| oauth_error_code(message);
    assert_eq!(
        code("Server returned error response: invalid_client: Client not found"),
        Some("invalid_client")
    );
    assert_eq!(
        code("Server returned error response: invalid_grant"),
        Some("invalid_grant")
    );
    assert_eq!(
        code("Server returned error response: unauthorized_client (see https://x)"),
        Some("unauthorized_client")
    );
    assert_eq!(code("Server returned error response: made_up: no"), None);
    assert_eq!(code("Request failed"), None);
}

#[test]
fn the_client_kind_is_read_from_the_client_id() {
    let kind = |client_id: &str| OAuthClientKind::of(&credentials_for(client_id));
    assert_eq!(
        kind("https://macro.example/oauth/client-metadata.json"),
        OAuthClientKind::ClientMetadataDocument
    );
    assert_eq!(kind("0f9a8b7c"), OAuthClientKind::DynamicRegistration);
}

fn credentials_for(client_id: &str) -> StoredCredentials {
    StoredCredentials::new(client_id.to_owned(), None, Vec::new(), None)
}

#[test]
fn expired_for_secs_counts_from_the_token_expiry() {
    let stored = credentials(Some(token("t", Some(60))), Some(1_000));
    assert_eq!(expired_for_secs(&stored, 1_060 + 3_600), Some(3_600));
    assert_eq!(expired_for_secs(&stored, 1_050), Some(-10));
    let undated = credentials(Some(token("t", Some(60))), None);
    assert_eq!(expired_for_secs(&undated, 5_000), None);
}

/// An expired token with no refresh token is answered from the row: a
/// refused refresh dropped the refresh token, so the server is not asked
/// again.
#[tokio::test]
async fn an_expired_token_with_nothing_to_refresh_it_requires_authorization() {
    let stored = credentials(Some(token("old", Some(60))), Some(1));
    let access = server_access(
        &record(Some(stored)),
        &by(),
        &local_http(),
        Arc::new(UntouchedStore),
    )
    .await
    .unwrap();
    assert_eq!(access, ServerAccess::AuthorizationRequired);
}

#[tokio::test]
async fn forgetting_drops_the_refresh_token_of_the_refused_grant() {
    let refused = expired_grant("client", "refresh-1");
    let store = MemoryStore::holding(vec![record(Some(refused.clone()))]);
    let changed = forget_refresh_token(&store, &record(None), &refused)
        .await
        .unwrap();
    assert!(changed);
    assert_eq!(stored_refresh_token(&store), None);
}

/// A concurrent refresh rotated the grant after the refused one was read:
/// the rotated grant is kept.
#[tokio::test]
async fn forgetting_leaves_a_replaced_grant_alone() {
    let refused = expired_grant("client", "refresh-1");
    let store = MemoryStore::holding(vec![record(Some(expired_grant("client", "refresh-2")))]);
    let changed = forget_refresh_token(&store, &record(None), &refused)
        .await
        .unwrap();
    assert!(!changed);
    assert_eq!(stored_refresh_token(&store), Some("refresh-2".to_owned()));
}

mod refresh {
    use super::*;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    /// An MCP server whose authorization server answers every refresh with
    /// `status` and `body`, expecting `refreshes` of them.
    async fn server(status: u16, body: serde_json::Value, refreshes: u64) -> MockServer {
        let server = MockServer::start().await;
        let base = server.uri();
        Mock::given(method("GET"))
            .and(path("/mcp"))
            .respond_with(ResponseTemplate::new(401).insert_header(
                "www-authenticate",
                format!(
                    "Bearer resource_metadata=\"{base}/.well-known/oauth-protected-resource/mcp\""
                )
                .as_str(),
            ))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/.well-known/oauth-protected-resource/mcp"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "resource": format!("{base}/mcp"),
                "authorization_servers": [base],
            })))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/.well-known/oauth-authorization-server"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "issuer": base,
                "authorization_endpoint": format!("{base}/authorize"),
                "token_endpoint": format!("{base}/token"),
                "registration_endpoint": format!("{base}/register"),
                "response_types_supported": ["code"],
                "code_challenge_methods_supported": ["S256"],
            })))
            .mount(&server)
            .await;
        Mock::given(method("POST"))
            .and(path("/token"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .expect(refreshes)
            .mount(&server)
            .await;
        server
    }

    fn row(server: &MockServer, grant: StoredCredentials) -> McpServerRecord {
        let mut row = record(Some(grant));
        row.url = format!("{}/mcp", server.uri());
        row
    }

    async fn access(
        row: &McpServerRecord,
        store: &Arc<MemoryStore>,
    ) -> Result<ServerAccess, AuthError> {
        let current = store.rows().remove(0);
        assert_eq!(current.url, row.url);
        server_access(&current, &by(), &local_http(), store.clone()).await
    }

    /// The alert's case: the server forgot the client registered for this
    /// grant. The first call asks it and drops the refresh token; the next
    /// is answered from the row.
    #[tokio::test]
    async fn a_forgotten_registered_client_ends_the_grant_after_one_refusal() {
        let server = server(
            401,
            serde_json::json!({ "error": "invalid_client", "error_description": "Client not found" }),
            1,
        )
        .await;
        let row = row(&server, expired_grant("dcr-client", "refresh-1"));
        let store = Arc::new(MemoryStore::holding(vec![row.clone()]));

        assert_eq!(
            access(&row, &store).await.unwrap(),
            ServerAccess::AuthorizationRequired
        );
        assert_eq!(stored_refresh_token(&store), None);
        assert_eq!(
            access(&row, &store).await.unwrap(),
            ServerAccess::AuthorizationRequired
        );
    }

    /// Macro's shared client refused is an app-wide fault: the error is
    /// raised and no user's grant is dropped.
    #[tokio::test]
    async fn a_refused_shared_client_is_an_error_and_keeps_the_grant() {
        let server = server(401, serde_json::json!({ "error": "invalid_client" }), 1).await;
        let row = row(
            &server,
            expired_grant("https://macro.example/oauth/client.json", "refresh-1"),
        );
        let store = Arc::new(MemoryStore::holding(vec![row.clone()]));

        let error = access(&row, &store).await.unwrap_err();
        assert!(
            matches!(error, AuthError::TokenRefreshFailed(_)),
            "{error:?}"
        );
        assert_eq!(stored_refresh_token(&store), Some("refresh-1".to_owned()));
    }

    #[tokio::test]
    async fn a_rejected_refresh_token_ends_the_grant_after_one_refusal() {
        let server = server(400, serde_json::json!({ "error": "invalid_grant" }), 1).await;
        let row = row(&server, expired_grant("dcr-client", "refresh-1"));
        let store = Arc::new(MemoryStore::holding(vec![row.clone()]));

        assert_eq!(
            access(&row, &store).await.unwrap(),
            ServerAccess::AuthorizationRequired
        );
        assert_eq!(stored_refresh_token(&store), None);
        assert_eq!(
            access(&row, &store).await.unwrap(),
            ServerAccess::AuthorizationRequired
        );
    }

    #[tokio::test]
    async fn a_refreshed_grant_is_written_back() {
        let server = server(
            200,
            serde_json::json!({
                "access_token": "fresh",
                "token_type": "bearer",
                "expires_in": 3600,
                "refresh_token": "refresh-2",
            }),
            1,
        )
        .await;
        let row = row(&server, expired_grant("dcr-client", "refresh-1"));
        let store = Arc::new(MemoryStore::holding(vec![row.clone()]));

        assert_eq!(
            access(&row, &store).await.unwrap(),
            ServerAccess::Bearer("fresh".to_owned())
        );
        assert_eq!(stored_refresh_token(&store), Some("refresh-2".to_owned()));
    }
}

#[tokio::test]
async fn static_auth_returns_bearer_or_sensitive_custom_header_without_network() {
    use integrations_core::models::StaticServerAuth;

    let mut bearer_row = record(None);
    bearer_row.static_auth = Some(StaticServerAuth::new("Bearer sk_static_1", None).unwrap());
    let bearer_access = server_access(&bearer_row, &by(), &local_http(), Arc::new(UntouchedStore))
        .await
        .unwrap();
    assert_eq!(
        bearer_access,
        ServerAccess::Bearer("sk_static_1".to_owned())
    );
    assert!(!format!("{bearer_access:?}").contains("sk_static_1"));

    let mut custom_row = record(None);
    custom_row.static_auth = Some(StaticServerAuth::new("sk_custom_2", Some("X-API-Key")).unwrap());
    let custom_access = server_access(&custom_row, &by(), &local_http(), Arc::new(UntouchedStore))
        .await
        .unwrap();
    match &custom_access {
        ServerAccess::Header { name, value } => {
            assert_eq!(name.as_str(), "x-api-key");
            assert_eq!(value.to_str().unwrap(), "sk_custom_2");
            assert!(value.is_sensitive());
        }
        other => panic!("expected Header access, got {other:?}"),
    }
    assert!(!format!("{custom_access:?}").contains("sk_custom_2"));
}
