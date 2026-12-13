use super::absolute_resource_metadata_url;
use axum::{
    body::Body,
    http::{Request, header::HOST},
};

fn request_with_host(host: &str, proto: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder()
        .uri("/mcp")
        .method("GET")
        .header(HOST, host);
    if let Some(proto) = proto {
        builder = builder.header("x-forwarded-proto", proto);
    }
    builder.body(Body::empty()).unwrap()
}

#[test]
fn resource_metadata_uses_path_style_well_known_on_the_gateway_host() {
    let request = request_with_host("gateway.macro.com", Some("https"));
    assert_eq!(
        absolute_resource_metadata_url(&request),
        "https://gateway.macro.com/mcp/.well-known/oauth-protected-resource"
    );
}

#[test]
fn resource_metadata_uses_path_style_well_known_on_the_legacy_host() {
    let request = request_with_host("mcp-server.macro.com", Some("https"));
    assert_eq!(
        absolute_resource_metadata_url(&request),
        "https://mcp-server.macro.com/mcp/.well-known/oauth-protected-resource"
    );
}

#[test]
fn resource_metadata_defaults_to_http_without_forwarded_proto() {
    let request = request_with_host("dev-gateway.macro.com", None);
    assert_eq!(
        absolute_resource_metadata_url(&request),
        "http://dev-gateway.macro.com/mcp/.well-known/oauth-protected-resource"
    );
}

const PRIVATE: &str = include_str!(
    "../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

fn agent_token(scope: Option<&str>, artifact_id: Option<uuid::Uuid>) -> String {
    macro_auth::macro_api_token::encode_macro_api_token(
        macro_auth::macro_api_token::EncodeMacroApiTokenArgs {
            fusionauth_id: "fixture".into(),
            macro_user_id: "macro|owner@example.com".into(),
            organization_id: None,
            issuer: "fixture".into(),
            private_key: PRIVATE.into(),
            expiry_seconds: 60,
            agent_id: Some(uuid::Uuid::from_u128(3)),
            agent_via: None,
            agent_correlation_id: Some(uuid::Uuid::from_u128(1)),
            agent_session_id: None,
            routine_id: None,
            routine_run: None,
            agent_scope: scope.map(str::to_owned),
            artifact_id,
        },
    )
    .unwrap()
}

/// MCP accepts no credential signed with a session's scope, nor an artifact
/// page's even if it signs none: its tools run at one path and their own
/// credentials would carry no scope.
#[tokio::test]
async fn a_scoped_code_mode_credential_is_refused() {
    use crate::{
        domain::{
            access_token_clients::AccessTokenClients,
            ports::{ClientRegistrationStore, RefreshTokenBindingStore},
        },
        test_support::FakeClientRegistry,
    };
    use axum::http::StatusCode;
    use std::sync::Arc;
    use tower::ServiceExt;

    let registry = Arc::new(FakeClientRegistry::default());
    let auth = super::BearerAuth {
        jwt_args: macro_auth::middleware::decode_jwt::JwtValidationArgs::testing_macro_token(
            "fixture", PUBLIC,
        ),
        clients: AccessTokenClients::new(
            Arc::clone(&registry) as Arc<dyn RefreshTokenBindingStore>,
            registry as Arc<dyn ClientRegistrationStore>,
        ),
        user_api_keys: None,
    };
    let app = axum::Router::new()
        .route("/mcp", axum::routing::post(|| async { StatusCode::OK }))
        .layer(axum::middleware::from_fn_with_state(
            auth,
            super::validate_bearer,
        ));
    let artifact = Some(uuid::Uuid::from_u128(0xa271));
    for (scope, artifact_id, expected) in [
        (Some("generation"), None, StatusCode::FORBIDDEN),
        (Some("no_send"), None, StatusCode::FORBIDDEN),
        (Some("newer"), None, StatusCode::FORBIDDEN),
        (Some("artifact_use"), artifact, StatusCode::FORBIDDEN),
        (None, artifact, StatusCode::FORBIDDEN),
        (None, None, StatusCode::OK),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(
                        axum::http::header::AUTHORIZATION,
                        format!("Bearer {}", agent_token(scope, artifact_id)),
                    )
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{scope:?} {artifact_id:?}");
    }
}

/// A Macro API token leaves the caller's opaque ids for the MCP route's
/// spans: the root FusionAuth id it was signed for, and no OAuth client.
#[tokio::test]
async fn an_api_token_carries_the_callers_opaque_ids() {
    use crate::{
        domain::{
            access_token_clients::AccessTokenClients,
            ports::{ClientRegistrationStore, RefreshTokenBindingStore},
        },
        test_support::FakeClientRegistry,
    };
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    let registry = Arc::new(FakeClientRegistry::default());
    let auth = super::BearerAuth {
        jwt_args: macro_auth::middleware::decode_jwt::JwtValidationArgs::testing_macro_token(
            "fixture", PUBLIC,
        ),
        clients: AccessTokenClients::new(
            Arc::clone(&registry) as Arc<dyn RefreshTokenBindingStore>,
            registry as Arc<dyn ClientRegistrationStore>,
        ),
        user_api_keys: None,
    };
    let seen = Arc::new(Mutex::new(None));
    let recorded = Arc::clone(&seen);
    let app = axum::Router::new()
        .route(
            "/mcp",
            axum::routing::post(move |request: Request<Body>| async move {
                *recorded.lock().unwrap() =
                    request.extensions().get::<super::McpCallerIds>().cloned();
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            auth,
            super::validate_bearer,
        ));

    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/mcp")
                .header(
                    axum::http::header::AUTHORIZATION,
                    format!("Bearer {}", agent_token(None, None)),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), axum::http::StatusCode::OK);
    assert_eq!(
        seen.lock().unwrap().take(),
        Some(super::McpCallerIds {
            fusionauth_user_id: Some("fixture".to_owned()),
            oauth_client_id: None,
        })
    );
}

/// User API keys that authenticate one key until it is revoked.
struct RevocableKey(std::sync::atomic::AtomicBool);

impl crate::domain::user_api_keys::McpUserApiKeys for RevocableKey {
    fn user<'a>(
        &'a self,
        key: &'a str,
    ) -> std::pin::Pin<
        Box<
            dyn Future<Output = Option<macro_user_id::user_id::MacroUserIdStr<'static>>>
                + Send
                + 'a,
        >,
    > {
        Box::pin(async move {
            (key == "mk_live" && !self.0.load(std::sync::atomic::Ordering::SeqCst)).then(|| {
                macro_user_id::user_id::MacroUserIdStr::parse_from_str("macro|owner@example.com")
                    .unwrap()
            })
        })
    }
}

/// Each authenticated request carries its credential to check again: a user
/// API key stops checking out once revoked, and a token while it is valid.
#[tokio::test]
async fn a_request_carries_its_credential_to_check_again() {
    use crate::{
        domain::{
            access_token_clients::AccessTokenClients,
            ports::{ClientRegistrationStore, RefreshTokenBindingStore},
        },
        test_support::FakeClientRegistry,
    };
    use std::sync::{Arc, Mutex};
    use tower::ServiceExt;

    let registry = Arc::new(FakeClientRegistry::default());
    let keys = Arc::new(RevocableKey(std::sync::atomic::AtomicBool::new(false)));
    let auth = super::BearerAuth {
        jwt_args: macro_auth::middleware::decode_jwt::JwtValidationArgs::testing_macro_token(
            "fixture", PUBLIC,
        ),
        clients: AccessTokenClients::new(
            Arc::clone(&registry) as Arc<dyn RefreshTokenBindingStore>,
            registry as Arc<dyn ClientRegistrationStore>,
        ),
        user_api_keys: Some(Arc::clone(&keys) as _),
    };
    let seen = Arc::new(Mutex::new(None));
    let recorded = Arc::clone(&seen);
    let app = axum::Router::new()
        .route(
            "/mcp",
            axum::routing::post(move |request: Request<Body>| async move {
                *recorded.lock().unwrap() = request
                    .extensions()
                    .get::<super::CredentialRecheck>()
                    .cloned();
            }),
        )
        .layer(axum::middleware::from_fn_with_state(
            auth,
            super::validate_bearer,
        ));
    let send = |request: axum::http::request::Builder| {
        let app = app.clone();
        async move {
            let response = app
                .oneshot(
                    request
                        .method("POST")
                        .uri("/mcp")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), axum::http::StatusCode::OK);
        }
    };

    send(Request::builder().header("x-macro-user-api-key", "mk_live")).await;
    let key = seen
        .lock()
        .unwrap()
        .take()
        .expect("a key request carries its credential");
    assert!(key.0.still_valid().await);
    keys.0.store(true, std::sync::atomic::Ordering::SeqCst);
    assert!(
        !key.0.still_valid().await,
        "a revoked key no longer checks out"
    );

    send(Request::builder().header(
        axum::http::header::AUTHORIZATION,
        format!("Bearer {}", agent_token(None, None)),
    ))
    .await;
    let token = seen
        .lock()
        .unwrap()
        .take()
        .expect("a token request carries its credential");
    assert!(token.0.still_valid().await);
}
