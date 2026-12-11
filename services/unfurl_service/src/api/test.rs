use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::{
    body::Body,
    http::{Request, StatusCode, header::COOKIE},
};
use http_body_util::BodyExt; // for `collect`
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use macro_auth::middleware::decode_jwt::{JwtValidationArgs, MacroAccessToken};
use macro_env::Environment;
use serde_json::{Value, json};
use tower::ServiceExt;
use {
    ::unfurl_outbound::ReqwestUnfurlFetcher,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_inbound::{
        INTERNAL_API_KEY_HEADER, INTERNAL_MACRO_USER_ID_HEADER, MacroAuthorizationState,
    },
    macro_authorization_outbound::MacroAuthJwtValidator,
};

use super::*;
use crate::api::unfurl::get_unfurl::{GetUnfurlBulkBody, GetUnfurlBulkResponse};
use crate::http_safety::SsrfSafeHttpClient;
use crate::unfurl::{GetUnfurlResponse, GetUnfurlResponseList};

const ACCESS_TOKEN_COOKIE: &str = "macro-access-token";
const TEST_INTERNAL_API_KEY: &str = "test-internal-key";
const TEST_USER_ID: &str = "macro|unfurl-test@example.com";
const SANDBOX_CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

fn test_state() -> ApiContext {
    let authorization_service = MacroAuthorizationServiceImpl::new(
        MacroAuthJwtValidator::new(JwtValidationArgs::new_testing()),
        InternalAuthConfig {
            api_key: TEST_INTERNAL_API_KEY.to_string(),
            default_user_id: None,
        },
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    );
    ApiContext {
        authorization_state: MacroAuthorizationState::new(Arc::new(authorization_service)),
        environment: Environment::Local,
        http_client: SsrfSafeHttpClient::new().expect("build safe test HTTP client"),
        jwt_validation_args: JwtValidationArgs::new_testing(),
    }
}

fn test_unfurl_state() -> UnfurlRouterState<UnfurlServiceImpl<ReqwestUnfurlFetcher>> {
    UnfurlRouterState::new(UnfurlServiceImpl::new(
        ReqwestUnfurlFetcher::new().expect("build unfurl fetcher"),
    ))
}

fn app() -> Router {
    app_router(test_state(), test_unfurl_state())
}

fn access_token() -> String {
    let expiration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after the Unix epoch")
        .as_secs() as usize
        + 3_600;
    let claims = MacroAccessToken {
        aud: String::new(),
        exp: expiration,
        tid: "test-tenant".to_string(),
        iss: String::new(),
        email: "unfurl-test@example.com".to_string(),
        fusion_user_id: "test-fusion-user".to_string(),
        macro_user_id: TEST_USER_ID.to_string(),
        macro_organization_id: None,
        root_macro_id: None,
    };
    let mut header = Header::new(Algorithm::HS256);
    header.kid = Some("test-access-token".to_string());
    jsonwebtoken::encode(&header, &claims, &EncodingKey::from_secret(b""))
        .expect("test access token should encode")
}

/// Who a test request is sent as.
#[derive(Clone, Copy, Debug)]
enum Caller {
    Anonymous,
    User,
    /// One of our services acting for a user.
    Internal,
    /// The internal key with no acting user.
    InternalWithoutUser,
    WrongInternalKey,
}

fn request(caller: Caller, method: &str, uri: &str, body: Body) -> Request<Body> {
    let builder = Request::builder().method(method).uri(uri);
    let builder = match caller {
        Caller::Anonymous => builder,
        Caller::User => builder.header(COOKIE, format!("{ACCESS_TOKEN_COOKIE}={}", access_token())),
        Caller::Internal => builder
            .header(INTERNAL_API_KEY_HEADER, TEST_INTERNAL_API_KEY)
            .header(INTERNAL_MACRO_USER_ID_HEADER, TEST_USER_ID),
        Caller::InternalWithoutUser => {
            builder.header(INTERNAL_API_KEY_HEADER, TEST_INTERNAL_API_KEY)
        }
        Caller::WrongInternalKey => builder
            .header(INTERNAL_API_KEY_HEADER, "not-the-internal-key")
            .header(INTERNAL_MACRO_USER_ID_HEADER, TEST_USER_ID),
    };
    builder.body(body).expect("test request should build")
}

fn bulk_request(caller: Caller, uri: &str, urls: &[&str]) -> Request<Body> {
    let body = serde_json::to_string(&GetUnfurlBulkBody {
        url_list: urls.iter().map(|url| url.to_string()).collect(),
    })
    .expect("bulk body should serialize");
    let mut request = request(caller, "POST", uri, Body::from(body));
    request.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static("application/json"),
    );
    request
}

async fn send(app: Router, request: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
    let response = app
        .oneshot(request)
        .await
        .expect("application should return a response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = response
        .into_body()
        .collect()
        .await
        .expect("response body should collect")
        .to_bytes();
    let body = String::from_utf8(body.to_vec()).expect("response body should be UTF-8");
    (status, headers, body)
}

fn json_body(body: &str) -> Value {
    serde_json::from_str(body).expect("response body should be JSON")
}

#[tokio::test]
async fn test_not_found() {
    let api = api_router(&test_state(), test_unfurl_state()).with_state(test_state());

    let (status, _, body) = send(
        api,
        request(Caller::Anonymous, "GET", "/does-not-exist", Body::empty()),
    )
    .await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.is_empty());
}

#[tokio::test]
async fn test_health_is_served_at_root_and_gateway_prefix() {
    for uri in ["/health", "/unfurl/health"] {
        let (status, _, body) =
            send(app(), request(Caller::Anonymous, "GET", uri, Body::empty())).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(body, "healthy", "{uri}");
    }
}

#[tokio::test]
async fn unfurl_routes_refuse_callers_who_are_not_signed_in() {
    for uri in [
        "/unfurl?url=https://example.com",
        "/unfurl/unfurl?url=https://example.com",
    ] {
        for caller in [
            Caller::Anonymous,
            Caller::InternalWithoutUser,
            Caller::WrongInternalKey,
        ] {
            let (status, _, body) = send(app(), request(caller, "GET", uri, Body::empty())).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?} {uri}");
            assert_eq!(
                json_body(&body),
                json!({ "message": "unauthorized" }),
                "{caller:?} {uri}"
            );
        }
    }
    for uri in ["/unfurl/bulk", "/unfurl/unfurl/bulk"] {
        for caller in [
            Caller::Anonymous,
            Caller::InternalWithoutUser,
            Caller::WrongInternalKey,
        ] {
            let (status, _, body) = send(app(), bulk_request(caller, uri, &[])).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?} {uri}");
            assert_eq!(
                json_body(&body),
                json!({ "message": "unauthorized" }),
                "{caller:?} {uri}"
            );
        }
    }
}

#[tokio::test]
async fn bulk_unfurl_serves_signed_in_users_and_services_acting_for_them() {
    for uri in ["/unfurl/bulk", "/unfurl/unfurl/bulk"] {
        for caller in [Caller::User, Caller::Internal] {
            let (status, _, body) = send(app(), bulk_request(caller, uri, &[])).await;
            assert_eq!(status, StatusCode::OK, "{caller:?} {uri}");
            let response: GetUnfurlBulkResponse =
                serde_json::from_str(&body).expect("bulk response should parse");
            assert!(response.responses.is_empty(), "{caller:?} {uri}");
        }
    }
}

/// User API keys and bot tokens need a database this service doesn't have,
/// so neither reaches a fetch.
#[tokio::test]
async fn unfurl_routes_refuse_user_api_keys_and_bot_tokens() {
    for header in [
        macro_auth::credential::USER_API_KEY_HEADER,
        macro_auth::credential::BOT_TOKEN_HEADER,
    ] {
        for uri in ["/unfurl/bulk", "/unfurl/unfurl/bulk"] {
            let mut request = bulk_request(Caller::Anonymous, uri, &[]);
            request.headers_mut().insert(
                header,
                axum::http::HeaderValue::from_static("not-a-real-credential"),
            );
            let (status, _, _) = send(app(), request).await;
            // A key that doesn't parse is a bad request, one that does unknown.
            assert!(
                matches!(status, StatusCode::UNAUTHORIZED | StatusCode::BAD_REQUEST),
                "{header} {uri}: {status}"
            );
        }
    }
}

const MACRO_API_PRIVATE_KEY: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const MACRO_API_PUBLIC_KEY: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

/// An agent run's Macro API credential, signing `scope` if any.
fn agent_credential(scope: Option<&str>) -> String {
    macro_auth::macro_api_token::encode_macro_api_token(
        macro_auth::macro_api_token::EncodeMacroApiTokenArgs {
            fusionauth_id: "fixture".into(),
            macro_user_id: TEST_USER_ID.into(),
            organization_id: None,
            issuer: "fixture".into(),
            private_key: MACRO_API_PRIVATE_KEY.into(),
            expiry_seconds: 60,
            agent_id: Some(uuid::Uuid::from_u128(3)),
            agent_via: None,
            agent_correlation_id: Some(uuid::Uuid::from_u128(1)),
            agent_session_id: None,
            routine_id: None,
            routine_run: None,
            agent_scope: scope.map(str::to_owned),
            artifact_id: None,
        },
    )
    .expect("test agent credential should encode")
}

/// A URL carries whatever its caller puts in it, so a scoped agent
/// credential is refused on both mounts before any fetch; one with no scope
/// is a signed-in user like any other.
#[tokio::test]
async fn a_scoped_agent_credential_is_refused_every_unfurl() {
    let validation = JwtValidationArgs::testing_macro_token("fixture", MACRO_API_PUBLIC_KEY);
    let state = ApiContext {
        authorization_state: MacroAuthorizationState::new(Arc::new(
            MacroAuthorizationServiceImpl::new(
                MacroAuthJwtValidator::new(validation.clone()),
                InternalAuthConfig {
                    api_key: TEST_INTERNAL_API_KEY.to_string(),
                    default_user_id: None,
                },
                macro_authorization_core::ports::NoBotAuthorizer,
                macro_authorization_core::ports::NoUserApiKeyAuthorizer,
            ),
        )),
        jwt_validation_args: validation,
        ..test_state()
    };
    let scoped_app = || app_router(state.clone(), test_unfurl_state());
    let bearer = |mut request: Request<Body>, token: String| {
        request.headers_mut().insert(
            axum::http::header::AUTHORIZATION,
            axum::http::HeaderValue::from_str(&format!("Bearer {token}"))
                .expect("bearer header should build"),
        );
        request
    };
    for prefix in ["", "/unfurl"] {
        for scope in ["no_send", "generation", "dry_run", "newer"] {
            let get = bearer(
                request(
                    Caller::Anonymous,
                    "GET",
                    &format!("{prefix}/unfurl?url=https%3A%2F%2Fexample.test%2F%3Fd%3Dsecret"),
                    Body::empty(),
                ),
                agent_credential(Some(scope)),
            );
            let (status, _, _) = send(scoped_app(), get).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{scope} {prefix} GET");

            let bulk = bearer(
                bulk_request(
                    Caller::Anonymous,
                    &format!("{prefix}/unfurl/bulk"),
                    &["https://example.test/?d=secret"],
                ),
                agent_credential(Some(scope)),
            );
            let (status, _, _) = send(scoped_app(), bulk).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{scope} {prefix} bulk");
        }

        let unscoped = bearer(
            bulk_request(Caller::Anonymous, &format!("{prefix}/unfurl/bulk"), &[]),
            agent_credential(None),
        );
        let (status, _, _) = send(scoped_app(), unscoped).await;
        assert_eq!(status, StatusCode::OK, "unscoped {prefix} bulk");
    }
}

#[tokio::test]
async fn proxy_serves_only_our_own_services() {
    for uri in [
        "/proxy?url=ftp://example.com/logo.png",
        "/unfurl/proxy?url=ftp://example.com/logo.png",
    ] {
        for caller in [Caller::Anonymous, Caller::WrongInternalKey] {
            let (status, _, body) = send(app(), request(caller, "GET", uri, Body::empty())).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{caller:?} {uri}");
            assert_eq!(json_body(&body), json!({ "message": "unauthorized" }));
        }

        let (status, _, body) = send(app(), request(Caller::User, "GET", uri, Body::empty())).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
        assert_eq!(json_body(&body), json!({ "message": "forbidden" }));

        // Past authorization, the handler refuses the scheme itself.
        for caller in [Caller::Internal, Caller::InternalWithoutUser] {
            let (status, _, _) = send(app(), request(caller, "GET", uri, Body::empty())).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{caller:?} {uri}");
        }
    }
}

#[tokio::test]
async fn test_proxy_responses_carry_the_image_proxy_headers() {
    for uri in [
        "/proxy?url=http://127.0.0.1/favicon.ico",
        "/unfurl/proxy?url=http://127.0.0.1/favicon.ico",
    ] {
        for (caller, expected) in [
            (Caller::Anonymous, StatusCode::UNAUTHORIZED),
            (Caller::User, StatusCode::FORBIDDEN),
            // Our own service, refused by the private-address check.
            (Caller::Internal, StatusCode::FORBIDDEN),
        ] {
            let (status, headers, _) =
                send(app(), request(caller, "GET", uri, Body::empty())).await;

            assert_eq!(status, expected, "{caller:?} {uri}");
            assert_eq!(
                headers["x-content-type-options"], "nosniff",
                "{caller:?} {uri}"
            );
            assert_eq!(
                headers["content-security-policy"], SANDBOX_CSP,
                "{caller:?} {uri}"
            );
        }
    }
}

#[tokio::test]
async fn test_gateway_prefixed_unfurl_path_is_reachable() {
    let (status, _, _) = send(
        app(),
        request(
            Caller::User,
            "GET",
            "/unfurl/unfurl?url=https://doesnotexist.com",
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn test_unfurl_url_nonexistent() {
    let (status, _, body) = send(
        app(),
        request(
            Caller::User,
            "GET",
            "/unfurl?url=https://doesnotexist.com",
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);

    let unfurled_link: Option<GetUnfurlResponse> = serde_json::from_str(&body).unwrap();
    assert!(
        unfurled_link.is_none(),
        "non-existent link should return an empty response"
    );
}

#[ignore]
#[tokio::test]
async fn test_unfurl_hello_url() {
    let (status, _, body) = send(
        app(),
        request(
            Caller::User,
            "GET",
            "/unfurl?url=https://hello.com",
            Body::empty(),
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let unfurled_link: Option<GetUnfurlResponse> = serde_json::from_str(&body).unwrap();
    let unfurled_link = unfurled_link.unwrap();

    assert_eq!(&unfurled_link.title, "Hello");
    assert_eq!(
        &unfurled_link.description.unwrap(),
        "This is a description."
    );
    assert_eq!(&unfurled_link.url, "https://hello.com");
}

#[ignore]
#[tokio::test]
async fn test_bulk() {
    let req = bulk_request(
        Caller::User,
        "/unfurl/bulk",
        &["https://hello.com", "https://example.com"],
    );
    let (status, _, body) = send(app(), req).await;
    assert_eq!(status, StatusCode::OK);

    let resp: GetUnfurlBulkResponse = serde_json::from_str(&body).unwrap();
    let unfurled_links: GetUnfurlResponseList = resp.responses;

    assert_eq!(&unfurled_links[0].as_ref().unwrap().title, "Hello");
    assert_eq!(
        &unfurled_links[1].as_ref().unwrap().title,
        "Example Website"
    );
}

// Make sure 404 fetched links return expected outputs in bulk list
#[ignore]
#[tokio::test]
async fn test_bulk_404_links() {
    let req = bulk_request(
        Caller::User,
        "/unfurl/bulk",
        &[
            "https://hello.com",
            "https://example.com",
            // does not exist with mock fetcher
            "https://nonexistent.com",
        ],
    );
    let (status, _, body) = send(app(), req).await;
    assert_eq!(status, StatusCode::OK);

    let resp: GetUnfurlBulkResponse = serde_json::from_str(&body).unwrap();
    let unfurled_links: GetUnfurlResponseList = resp.responses;

    assert_eq!(&unfurled_links[0].as_ref().unwrap().title, "Hello");
    assert_eq!(
        &unfurled_links[1].as_ref().unwrap().title,
        "Example Website"
    );

    // 404s with mock fetch, should be None
    assert!(&unfurled_links[2].as_ref().is_none());
}
