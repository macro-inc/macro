use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use harnesses::domain::{
    models::{Harness, HarnessOwner},
    ports::MockHarnessRepo,
};
use macro_authorization::{
    CredentialOrigin, HarnessAuthentication, HarnessAuthorizationOwner, HarnessAuthorizer,
    InternalAuthConfig, MacroAuthorizationError, MacroAuthorizationServiceImpl,
    MacroUserAuthentication, NoBotAuthorizer, NoUserApiKeyAuthorizer, NoopMacroAuthJwtValidator,
};
use macro_user_id::user_id::MacroUserIdStr;
use tower::ServiceExt as _;

const HOSTED: HarnessId = HarnessId::new_from_uuid(uuid::Uuid::from_u128(1));
const PAIRED: HarnessId = HarnessId::new_from_uuid(uuid::Uuid::from_u128(0x4a125a));
const PATH: &str = "/runtime/telemetry-assertion";
const KEY_ID: &str = "fixture-key";

#[derive(Clone)]
struct FixtureAuthorizer;

impl HarnessAuthorizer for FixtureAuthorizer {
    async fn authorize_harness(
        &self,
        token: &str,
        _acting_user_claim: Option<String>,
    ) -> Result<HarnessAuthentication, rootcause::Report<MacroAuthorizationError>> {
        let harness_id = match token {
            "mhns_local_hosted" => HOSTED,
            "mhns_local_paired" | "mhns_e2e" => PAIRED,
            "mhns_local_deleted" => HarnessId::new_from_uuid(uuid::Uuid::from_u128(3)),
            _ => {
                return Err(rootcause::Report::new(
                    MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(HarnessAuthentication {
            harness_id,
            token_id: uuid::Uuid::nil(),
            owner: HarnessAuthorizationOwner::User {
                user_id: "macro|fixture@example.com".to_owned(),
            },
            acting_user: MacroUserAuthentication {
                origin: CredentialOrigin::Harness,
                agent_id: None,
                agent_via: None,
                routine_id: None,
                macro_user_id: MacroUserIdStr::try_from_email("fixture@example.com").unwrap(),
                user_context: Default::default(),
            },
        })
    }
}

fn fixture_router(pem: Option<&str>) -> Router {
    let mut harnesses = MockHarnessRepo::new();
    harnesses.expect_get_harness().returning(|id| {
        Box::pin(async move {
            if !matches!(id, HOSTED | PAIRED) {
                return Ok(None);
            }
            let computer_id =
                (id == HOSTED).then(|| "00000000-0000-0000-0000-000000000011".parse().unwrap());
            Ok(Some(Harness {
                allow_permission_bypass: false,
                id,
                kind: "macrod".to_owned(),
                name: "fixture".to_owned(),
                owner: HarnessOwner::User {
                    user_id: "macro|fixture@example.com".to_owned(),
                },
                access: Default::default(),
                shared_team_ids: Vec::new(),
                created_by: "macro|fixture@example.com".to_owned(),
                created_at: chrono::Utc::now(),
                updated_at: chrono::Utc::now(),
                connected: true,
                last_connected_at: None,
                computer_id,
                team_agent_user_id: None,
                claude_mode: Default::default(),
            }))
        })
    });
    let auth = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: "local-only".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )
    .with_harness_authorizer(FixtureAuthorizer);

    router(
        pem,
        Some(KEY_ID),
        Environment::Local,
        harnesses,
        MacroAuthorizationState::new(Arc::new(auth)),
    )
    .unwrap()
}

fn request(token: Option<&str>) -> Request<Body> {
    let mut request = Request::builder().method("POST").uri(PATH).header(
        "x-macro-computer-id",
        "00000000-0000-0000-0000-000000000099",
    );
    if let Some(token) = token {
        request = request.header("x-macro-harness-token", token);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn an_unconfigured_issuer_exposes_no_route() {
    for config in [None, Some("   ")] {
        let response = fixture_router(config)
            .oneshot(request(Some("mhns_local_paired")))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn signed_claims_come_from_the_harness_and_verified_binding() {
    use jsonwebtoken::{DecodingKey, Validation, decode};
    use std::process::Command;

    let directory = tempfile::tempdir().unwrap();
    let private_key = directory.path().join("private.pem");
    assert!(
        Command::new("openssl")
            .args(["genpkey", "-algorithm", "Ed25519", "-out"])
            .arg(&private_key)
            .status()
            .unwrap()
            .success()
    );
    let public_key = Command::new("openssl")
        .args(["pkey", "-pubout", "-in"])
        .arg(&private_key)
        .output()
        .unwrap();
    assert!(public_key.status.success());
    let decoding_key = DecodingKey::from_ed_pem(&public_key.stdout).unwrap();
    let mut validation = Validation::new(Algorithm::EdDSA);
    validation.set_audience(&[AUDIENCE]);
    validation.set_issuer(&[ISSUER]);
    validation.validate_nbf = true;
    let app = fixture_router(Some(&std::fs::read_to_string(private_key).unwrap()));

    for token in [None, Some("mhns_wrong"), Some("mhns_local_deleted")] {
        assert_eq!(
            app.clone().oneshot(request(token)).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }
    for (token, expected_harness, expected_computer) in [
        (
            "mhns_local_hosted",
            HOSTED,
            Some("00000000-0000-0000-0000-000000000011"),
        ),
        ("mhns_local_paired", PAIRED, None),
    ] {
        let response = app.clone().oneshot(request(Some(token))).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        let bytes = to_bytes(response.into_body(), 4096).await.unwrap();
        let body: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let signed = decode::<serde_json::Value>(
            body["token"].as_str().unwrap(),
            &decoding_key,
            &validation,
        )
        .unwrap();
        assert_eq!(signed.header.kid.as_deref(), Some(KEY_ID));
        let claims = signed.claims;
        assert_eq!(claims["iat"], claims["nbf"]);
        assert_eq!(
            claims["jti"]
                .as_str()
                .unwrap()
                .parse::<uuid::Uuid>()
                .unwrap()
                .get_version_num(),
            4
        );
        assert_eq!(claims["env"], "local");
        assert_eq!(claims["harness_id"], expected_harness.to_string());
        assert_eq!(
            claims
                .get("computer_id")
                .and_then(serde_json::Value::as_str),
            expected_computer
        );
        assert_eq!(
            claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(),
            900
        );
        assert!(!claims.to_string().contains("fixture@example.com"));
        assert!(!String::from_utf8_lossy(&bytes).contains(token));
    }
}

/// Serve the real PostgreSQL-backed issuer against a seeded loopback database.
#[tokio::test]
#[ignore = "local replay fixture with a generated key on stdin and a seeded PostgreSQL database"]
async fn serve_local_replay_issuer() {
    use harnesses::outbound::pg_harness_repo::PgHarnessRepo;
    use macro_authorization::{PgHarnessAuthorizationRepo, PgHarnessAuthorizer};

    let database = database_env_vars::DatabaseUrl::new().unwrap().to_string();
    let url = macro_service_urls::Url::parse(&database).unwrap();
    assert!(matches!(
        url.host_str(),
        Some("localhost" | "127.0.0.1" | "[::1]")
    ));
    let pool = sqlx::PgPool::connect(&database).await.unwrap();
    let auth = MacroAuthorizationServiceImpl::new(
        NoopMacroAuthJwtValidator,
        InternalAuthConfig {
            api_key: "local-only".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    )
    .with_harness_authorizer(PgHarnessAuthorizer::new(PgHarnessAuthorizationRepo::new(
        pool.clone(),
    )));
    let private_key = std::io::read_to_string(std::io::stdin()).unwrap();
    let private_key = (!private_key.is_empty()).then_some(private_key.as_str());
    let app = router(
        private_key,
        Some(KEY_ID),
        Environment::Local,
        PgHarnessRepo::new(pool),
        MacroAuthorizationState::new(Arc::new(auth)),
    )
    .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    println!("http://{}{}", listener.local_addr().unwrap(), PATH);
    axum::serve(listener, app).await.unwrap();
}
