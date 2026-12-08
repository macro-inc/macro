use super::*;
use axum::{
    body::{Body, to_bytes},
    http::Request,
};
use macro_user_id::user_id::MacroUserIdStr;
use tower::ServiceExt as _;
use {
    harnesses_core::models::Harness, harnesses_core::models::HarnessOwner,
    harnesses_core::ports::MockHarnessRepo,
};
use {
    macro_authorization_core::models::CredentialOrigin,
    macro_authorization_core::models::HarnessAuthentication,
    macro_authorization_core::models::HarnessAuthorizationOwner,
    macro_authorization_core::models::InternalAuthConfig,
    macro_authorization_core::models::MacroAuthorizationError,
    macro_authorization_core::models::MacroUserAuthentication,
    macro_authorization_core::ports::HarnessAuthorizer,
    macro_authorization_core::ports::NoBotAuthorizer,
    macro_authorization_core::ports::NoUserApiKeyAuthorizer,
    macro_authorization_core::service::MacroAuthorizationServiceImpl,
    macro_authorization_outbound::NoopMacroAuthJwtValidator,
};

const HOSTED: HarnessId = HarnessId::new_from_uuid(uuid::Uuid::from_u128(1));
const REPO_FAILURE: HarnessId = HarnessId::new_from_uuid(uuid::Uuid::from_u128(4));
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
            "mhns_fixture_lookup" => REPO_FAILURE,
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
                artifact_id: None,
                macro_user_id: MacroUserIdStr::try_from_email("fixture@example.com").unwrap(),
                user_context: Default::default(),
            },
        })
    }
}

fn fixture_harness(id: HarnessId) -> Harness {
    let computer_id =
        (id == HOSTED).then(|| "00000000-0000-0000-0000-000000000011".parse().unwrap());
    Harness {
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
    }
}

fn fixture_router(pem: Option<&str>) -> Router {
    let mut harnesses = MockHarnessRepo::new();
    harnesses.expect_get_harness().returning(|id| {
        Box::pin(async move {
            if id == REPO_FAILURE {
                anyhow::bail!("fixture-private-repository-error");
            }
            if !matches!(id, HOSTED | PAIRED) {
                return Ok(None);
            }
            Ok(Some(fixture_harness(id)))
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
        let app = crate::api::mount_at_root_and_prefix(
            fixture_router(config),
            crate::api::GATEWAY_PATH_PREFIX,
        );
        for path in [
            PATH.to_owned(),
            format!("{}{PATH}", crate::api::GATEWAY_PATH_PREFIX),
        ] {
            let mut request = request(Some("mhns_local_paired"));
            *request.uri_mut() = path.parse().unwrap();
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                StatusCode::NOT_FOUND
            );
        }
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
    let pem = std::fs::read_to_string(private_key).unwrap();
    let app = fixture_router(Some(&pem));
    let captured = CapturedLogs::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _capture = tracing::subscriber::set_default(subscriber);
    let response = app
        .clone()
        .oneshot(request(Some("mhns_fixture_lookup")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert!(captured.text().contains("harness_lookup"));
    assert!(!captured.text().contains("fixture-private-repository-error"));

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
        let output = captured.text();
        for secret in [
            token,
            "mhns_fixture_lookup",
            body["token"].as_str().unwrap(),
            &pem,
        ] {
            assert!(!output.contains(secret), "issuer tracing contains a secret");
        }
    }
}

#[derive(Clone, Default)]
struct CapturedLogs(Arc<std::sync::Mutex<Vec<u8>>>);

impl CapturedLogs {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test]
async fn signing_failures_log_only_the_error_class() {
    use crate::config::MacrodTelemetrySigningKey;

    let captured = CapturedLogs::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _capture = tracing::subscriber::set_default(subscriber);
    const MALFORMED: &str = concat!(
        "-----BEGIN ",
        "PRIVATE KEY-----\n",
        "fixture-private-pem\n",
        "-----END ",
        "PRIVATE KEY-----"
    );
    assert!(Signer::new(MALFORMED, KEY_ID, Environment::Local).is_err());
    let key = MacrodTelemetrySigningKey::new_testing(MALFORMED);
    assert_eq!(format!("{key:?}"), "[REDACTED]");
    assert!(captured.text().contains("invalid_signing_key"));

    let signer = Signer {
        key: EncodingKey::from_secret(b"fixture-invalid-signing-key"),
        header: Header::new(Algorithm::EdDSA),
        environment: Environment::Local,
    };
    let mut harnesses = MockHarnessRepo::new();
    // Use the actual issue path; the repository lookup already has coverage
    // independently of the chosen key.
    harnesses
        .expect_get_harness()
        .returning(|id| Box::pin(async move { Ok(Some(fixture_harness(id))) }));
    let issuer = Issuer { signer, harnesses };
    assert!(matches!(
        issuer.issue(PAIRED).await,
        Err(IssueError::Unavailable)
    ));
    let output = captured.text();
    assert!(output.contains("signing"));
    assert!(output.contains("macrod telemetry assertion unavailable"));
    for secret in [
        "PRIVATE KEY",
        "fixture-private-pem",
        "fixture-invalid-signing-key",
    ] {
        assert!(
            !output.contains(secret),
            "issuer tracing contains signing material"
        );
    }
}

/// Serve the real PostgreSQL-backed issuer against a seeded loopback database.
#[tokio::test]
#[ignore = "local replay fixture with a generated key on stdin and a seeded PostgreSQL database"]
async fn serve_local_replay_issuer() {
    use harnesses_outbound::pg_harness_repo::PgHarnessRepo;
    use {
        macro_authorization_outbound::PgHarnessAuthorizationRepo,
        macro_authorization_outbound::PgHarnessAuthorizer,
    };

    let database = datastore_env_vars::DatabaseUrl::new().unwrap().to_string();
    let url = service_urls::Url::parse(&database).unwrap();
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

    let app = crate::api::mount_at_root_and_prefix(app, crate::api::GATEWAY_PATH_PREFIX);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    println!("http://{}{}", listener.local_addr().unwrap(), PATH);
    axum::serve(listener, app).await.unwrap();
}
