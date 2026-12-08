use super::*;
use crate::config::{Environment, StaticFileServiceDynamodbTableName, StaticStorageBucket};
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use macro_auth::{
    InternalApiKey,
    macro_api_token::{EncodeMacroApiTokenArgs, encode_macro_api_token},
};
use sha2::Digest as _;
use tower::ServiceExt;

const PRIVATE: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.private.pem"
);
const PUBLIC: &str = include_str!(
    "../../../../tooling/xtask/crates/xtask_local/src/local/identity/macro-api-token.local.public.pem"
);

/// The real router over clients that are never called: every request below
/// is answered before a handler would reach AWS.
fn service() -> Router {
    use aws_sdk_s3::config::{BehaviorVersion, Region};
    let aws = macro_aws_config::SdkConfig::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .build();
    service_with(aws, macro_authorization_core::ports::NoUserApiKeyAuthorizer)
}

/// The real router over `aws`, with `user_api_keys` deciding user API keys.
fn service_with(
    aws: macro_aws_config::SdkConfig,
    user_api_keys: impl macro_authorization_core::ports::UserApiKeyAuthorizer,
) -> Router {
    let jwt = JwtValidationArgs::testing_macro_token("fixture", PUBLIC);
    let config = Config {
        environment: Environment::Local,
        port: 0,
        static_file_service_dynamodb_table_name: StaticFileServiceDynamodbTableName::new_testing(
            "files",
        ),
        static_storage_bucket: StaticStorageBucket::new_testing("bucket"),
        internal_api_key: InternalApiKey::Comptime("internal"),
        database_url: datastore_env_vars::DatabaseUrl::Comptime("postgres://unused"),
    };
    let state = AppState {
        metadata_client: DynamodbClient::new(&aws, "files".to_owned()),
        storage_client: Arc::new(S3Client::new(
            aws_sdk_s3::Client::new(&aws),
            "bucket".to_owned(),
        )),
        sqs_client: aws_sdk_sqs::Client::new(&aws),
        config: Arc::new(config),
        public_url: Arc::new(StaticFilePublicUrl::local()),
        authorization_state: MacroAuthorizationState::new(Arc::new(AuthorizationService::new(
            MacroAuthJwtValidator::new(jwt.clone()),
            InternalAuthConfig {
                api_key: "internal".to_owned(),
                default_user_id: Some(MACRO_INTERNAL_USER_ID.to_owned()),
            },
            macro_authorization_core::ports::NoBotAuthorizer,
            user_api_keys,
        ))),
    };
    app(state, jwt)
}

fn credential(scope: Option<&str>) -> String {
    encode_macro_api_token(EncodeMacroApiTokenArgs {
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
        routine_cascade: None,
        agent_scope: scope.map(str::to_owned),
        artifact_id: None,
    })
    .unwrap()
}

async fn status(method: &str, path: &str, bearer: Option<String>) -> StatusCode {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(bearer) = bearer {
        request = request.header("authorization", format!("Bearer {bearer}"));
    }
    service()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap()
        .status()
}

/// A generation session's credential changes no files, on either mount,
/// while reads and other callers reach the routes as before.
#[tokio::test]
async fn a_scoped_credential_is_refused_outside_its_scope() {
    for prefix in ["/api", "/internal"] {
        for (method, path) in [
            ("DELETE", "/file/01a1"),
            ("PUT", "/file"),
            ("POST", "/file/bulk-delete"),
        ] {
            let path = format!("{prefix}{path}");
            for scope in ["generation", "newer"] {
                assert_eq!(
                    status(method, &path, Some(credential(Some(scope)))).await,
                    StatusCode::FORBIDDEN,
                    "{scope} {method} {path}"
                );
            }
            // Without a scope the route's own authentication answers.
            assert_ne!(
                status(method, &path, None).await,
                StatusCode::FORBIDDEN,
                "{method} {path}"
            );
        }
    }
    assert_eq!(
        status("GET", "/api/health", Some(credential(Some("generation")))).await,
        StatusCode::OK
    );
}

/// A file has no trash, so an artifact's page that may change things still
/// deletes none, one at a time or in bulk; uploading is the route's own to
/// answer.
#[tokio::test]
async fn an_artifact_page_deletes_no_file() {
    let page = encode_macro_api_token(EncodeMacroApiTokenArgs {
        fusionauth_id: "fixture".into(),
        macro_user_id: "macro|viewer@example.com".into(),
        organization_id: None,
        issuer: "fixture".into(),
        private_key: PRIVATE.into(),
        expiry_seconds: 60,
        agent_id: None,
        agent_via: None,
        agent_correlation_id: None,
        agent_session_id: None,
        routine_id: None,
        routine_run: None,
        agent_scope: Some("artifact_use".into()),
        artifact_id: Some(uuid::Uuid::from_u128(0xa271)),
    })
    .unwrap();
    for (method, path) in [
        ("DELETE", "/api/file/01a1"),
        ("POST", "/api/file/bulk-delete"),
    ] {
        assert_eq!(
            status(method, path, Some(page.clone())).await,
            StatusCode::FORBIDDEN,
            "{method} {path}"
        );
    }
    assert_ne!(
        status("PUT", "/api/file", Some(page)).await,
        StatusCode::FORBIDDEN
    );
}

const AGENT_KEY: &str = "mak_static_files_agent_key";

/// A user with an API key, as an agent teammate has.
async fn user_with_key(pool: &sqlx::PgPool) {
    let macro_user_id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
    )
    .bind(macro_user_id)
    .bind("agent@example.com")
    .bind(format!("stripe_{macro_user_id}"))
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#)
        .bind("macro|agent@example.com")
        .bind("agent@example.com")
        .bind(macro_user_id)
        .execute(pool)
        .await
        .unwrap();
    let hash: [u8; 32] = sha2::Sha256::digest(AGENT_KEY.as_bytes()).into();
    sqlx::query(r#"INSERT INTO "UserApiKey" (id, name, user_id, hash) VALUES ($1, $2, $3, $4)"#)
        .bind(uuid::Uuid::new_v4())
        .bind("teammate")
        .bind("macro|agent@example.com")
        .bind(&hash[..])
        .execute(pool)
        .await
        .unwrap();
}

/// DynamoDB that takes every write: the metadata row a presign writes.
async fn dynamodb() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let stand_in = Router::new().fallback(|| async {
        (
            [("content-type", "application/x-amz-json-1.0")],
            "{}".to_owned(),
        )
    });
    tokio::spawn(async move { axum::serve(listener, stand_in).await });
    format!("http://{address}")
}

async fn presign(router: Router, key: &str) -> (StatusCode, serde_json::Value) {
    let response = router
        .oneshot(
            Request::builder()
                .method("PUT")
                .uri("/api/file")
                .header("x-macro-user-api-key", key)
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"file_name":"screenshot.png","content_type":"image/png","content_length":4}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
    )
}

/// An agent teammate stores a screenshot with its user API key: the key is
/// looked up in MacroDB, and an unknown key is refused.
#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn a_user_api_key_gets_a_presigned_upload_and_an_unknown_one_is_refused(pool: sqlx::PgPool) {
    use aws_sdk_s3::config::{BehaviorVersion, Credentials, Region, SharedCredentialsProvider};
    user_with_key(&pool).await;
    let aws = macro_aws_config::SdkConfig::builder()
        .behavior_version(BehaviorVersion::latest())
        .region(Region::new("us-east-1"))
        .endpoint_url(dynamodb().await)
        .credentials_provider(SharedCredentialsProvider::new(Credentials::new(
            "test", "test", None, None, "test",
        )))
        .build();
    let keys = || {
        macro_authorization_outbound::PgUserApiKeyAuthorizer::new(
            macro_authorization_outbound::PgUserApiKeyAuthorizationRepo::new(pool.clone()),
        )
    };

    let (status, body) = presign(service_with(aws.clone(), keys()), AGENT_KEY).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        body["upload_url"]
            .as_str()
            .is_some_and(|url| !url.is_empty())
    );

    let (status, _) = presign(service_with(aws, keys()), "mak_nobody").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Every request runs inside the shared request-id and tracing layer, which
/// adopts a caller's `traceparent`: an upload joins the caller's trace.
#[tokio::test]
async fn a_request_runs_in_the_request_id_and_tracing_layer() {
    let response = service()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .header(
                    "traceparent",
                    "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(
        response.headers().contains_key("x-request-id"),
        "no x-request-id: the tracing layer is not on the router"
    );
}
