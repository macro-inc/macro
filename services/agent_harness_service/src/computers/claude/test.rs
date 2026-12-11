use std::sync::Arc;

use hosted_runtimes_core::models::FleetAttachment;

#[derive(Clone)]
struct TestIdentity;

impl macro_authorization_core::ports::JwtValidator for TestIdentity {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        let user_id = match jwt {
            "owner" => "macro|owner@example.com",
            "other" => "macro|other@example.com",
            "reader" => "macro|reader@example.com",
            "user" => "macro|user@example.com",
            "resident" => "macro|resident@example.com",
            _ => {
                return Err(rootcause::Report::new(
                    macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user_id.to_owned(),
                fusion_user_id: "test-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
        })
    }
}

/// An account manager's key for the owner's account.
const MANAGER_KEY: &str = "mak_manager";
/// The owner's own API key.
const OWNER_KEY: &str = "mak_owner";

/// Admits [`MANAGER_KEY`] and [`OWNER_KEY`], both acting as the owner.
#[derive(Clone)]
struct Keys;

impl macro_authorization_core::ports::UserApiKeyAuthorizer for Keys {
    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        let account_manager = match api_key {
            OWNER_KEY => None,
            MANAGER_KEY => Some(macro_authorization_core::models::AccountManagerCredential {
                grant_id: uuid::Uuid::nil(),
                manager_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
                    "macro|agent@example.com".to_owned(),
                )
                .unwrap(),
                via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                scopes: macro_authorization_core::models::ScopeSet::ALL,
            }),
            _ => {
                return Err(rootcause::Report::new(
                    macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
                ));
            }
        };
        Ok(macro_authorization_core::models::AuthorizedUserApiKey {
            user_context: model_user::UserContext {
                user_id: "macro|owner@example.com".to_owned(),
                fusion_user_id: "test-user".to_owned(),
                permissions: None,
                organization_id: None,
            },
            account_manager,
        })
    }
}

/// Signing the computer into a Claude account outlasts an account manager's
/// access: its key is refused before harnessd hears of it, while the owner's
/// own key and session still start and complete a sign-in.
#[tokio::test]
async fn an_account_managers_key_cannot_sign_a_computer_in_to_claude() {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use harness_id::HarnessId;
    use tower::ServiceExt as _;

    let (app, transport, _tasks) = claude_routes(true, FleetAttachment::Attached, None);
    let routes = [
        ("claude-sign-in", ""),
        ("claude-sign-in/complete", r#"{"code":"test-code"}"#),
    ];
    let send = |suffix: &str, body: &'static str, header: &str, value: &str| {
        app.clone().oneshot(
            Request::post(format!("/harnesses/{}/{suffix}", HarnessId::TEST_A))
                .header(header, value)
                .header("content-type", "application/json")
                .body(Body::from(body))
                .unwrap(),
        )
    };
    for (suffix, body) in routes {
        let response = send(suffix, body, "x-macro-user-api-key", MANAGER_KEY)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{suffix}");
        let text = to_bytes(response.into_body(), 4096).await.unwrap();
        assert!(
            String::from_utf8_lossy(&text)
                .contains(macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL),
            "{suffix}"
        );
    }
    assert!(transport.requests.lock().unwrap().is_empty());

    for (header, value) in [
        ("x-macro-user-api-key", OWNER_KEY),
        ("authorization", "Bearer owner"),
    ] {
        for (suffix, body) in routes {
            let response = send(suffix, body, header, value).await.unwrap();
            assert_ne!(
                response.status(),
                StatusCode::FORBIDDEN,
                "{header} {suffix}"
            );
        }
    }
    assert_eq!(transport.requests.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn computer_routes_require_harness_management_and_mode_reads_persisted_state() {
    computer_route_access(true, None, FleetAttachment::Attached).await;
}

#[tokio::test]
async fn computer_claude_sign_in_refuses_flag_off() {
    computer_route_access(false, Some("claude-sign-in"), FleetAttachment::Detached).await;
}

#[tokio::test]
async fn computer_claude_complete_refuses_flag_off() {
    computer_route_access(
        false,
        Some("claude-sign-in/complete"),
        FleetAttachment::Detached,
    )
    .await;
}

#[tokio::test]
async fn computer_claude_sign_out_refuses_flag_off() {
    computer_route_access(false, Some("claude-sign-out"), FleetAttachment::Detached).await;
}

#[tokio::test]
async fn computer_claude_mode_refuses_flag_off() {
    computer_route_access(false, Some("claude-mode"), FleetAttachment::Detached).await;
}

#[tokio::test]
async fn computer_account_routes_refuse_detached_fleet_after_authorization() {
    computer_route_access(true, None, FleetAttachment::Detached).await;
}

/// The Claude routes over one computer harness `owner` manages; with
/// `team_agent`, the computer is that agent teammate's.
fn claude_routes(
    enabled: bool,
    fleet_attachment: FleetAttachment,
    team_agent: Option<&'static str>,
) -> (
    axum::Router,
    Arc<crate::computers::harnessd::fakes::FakeHarnessd>,
    tokio_util::task::TaskTracker,
) {
    use {
        harnesses_core::models::ClaudeMode, harnesses_core::models::Harness,
        harnesses_core::models::HarnessOwner, harnesses_core::ports::MockComputerTeamAgents,
        harnesses_core::ports::MockHarnessRepo, harnesses_core::service::HarnessServiceImpl,
    };
    use {
        macro_authorization_core::models::InternalAuthConfig,
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::service::MacroAuthorizationServiceImpl,
        macro_authorization_inbound::MacroAuthorizationState,
    };

    let mut repo = MockHarnessRepo::new();
    repo.expect_get_harness().returning(|id| {
        Box::pin(async move {
            Ok(Some(Harness {
                id,
                kind: "macrod".to_owned(),
                name: "Computer".to_owned(),
                owner: HarnessOwner::User {
                    user_id: "macro|owner@example.com".to_owned(),
                },
                created_by: "macro|owner@example.com".to_owned(),
                created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                updated_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                allow_permission_bypass: false,
                access: Default::default(),
                shared_team_ids: Vec::new(),
                connected: false,
                last_connected_at: None,
                computer_id: Some(computer_id::ComputerId::new_from_uuid(
                    uuid::Uuid::from_u128(1),
                )),
                team_agent_user_id: None,
                claude_mode: ClaudeMode::OwnAccount,
            }))
        })
    });
    repo.expect_active_account_login()
        .returning(|harness_id, provider| {
            Box::pin(async move {
                Ok(Some(harnesses_core::account_logins::HarnessAccountLogin {
                    id: uuid::Uuid::from_u128(0x1001),
                    harness_id,
                    account: harnesses_core::account_logins::ProviderAccount {
                        id: uuid::Uuid::from_u128(0x2001),
                        provider,
                        identity: harnesses_core::account_logins::ProviderAccountIdentity {
                            external_account_id: "sha256:0123456789abcdef0123456789abcdef"
                                .to_owned(),
                        },
                    },
                    signed_in_by: Some(
                        macro_user_id::user_id::MacroUserIdStr::try_from(
                            "macro|owner@example.com".to_owned(),
                        )
                        .unwrap(),
                    ),
                    signed_in_at: "2026-01-02T00:00:00Z".parse().unwrap(),
                    expires_at: None,
                    signed_out_at: None,
                }))
            })
        });
    repo.expect_harness_access().returning(|_, caller| {
        Box::pin(async move {
            Ok(match caller.as_ref() {
                "macro|owner@example.com" => harnesses_core::models::HarnessAccess::Owner,
                _ => harnesses_core::models::HarnessAccess::None,
            })
        })
    });
    let authorization = MacroAuthorizationServiceImpl::new(
        TestIdentity,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        Keys,
    );
    let tasks = tokio_util::task::TaskTracker::new();
    let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
    for user in ["macro|owner@example.com", "macro|other@example.com"] {
        flags.set(
            macro_user_id::user_id::MacroUserIdStr::try_from(user.to_owned()).unwrap(),
            Ok(feature_flags_core::FlagSnapshot::new([(
                feature_flags_core::flags::ENABLE_MACRO_COMPUTERS.into(),
                feature_flags_core::FlagValue::Boolean(enabled),
            )])),
        );
    }
    let mut team_agents = MockComputerTeamAgents::new();
    team_agents
        .expect_team_agents_of()
        .returning(move |computers| {
            let agents = team_agent
                .into_iter()
                .flat_map(|agent| {
                    computers.iter().map(move |computer| {
                        (
                            *computer,
                            macro_user_id::user_id::MacroUserIdStr::try_from(agent.to_owned())
                                .unwrap(),
                        )
                    })
                })
                .collect();
            Box::pin(async move { Ok(agents) })
        });
    let harnesses = Arc::new(HarnessServiceImpl::new(repo, team_agents));
    // The repo mock expects no login write; harnessd records every request.
    let transport = Arc::new(crate::computers::harnessd::fakes::FakeHarnessd::new(|_| {
        harnessd_protocol::Response::SignedOut {
            agent: harnessd_protocol::AgentProvider::Claude,
        }
    }));
    let harnessd = crate::computers::harnessd::Harnessd::new(
        transport.clone(),
        Arc::new(crate::computers::harnessd::fakes::FakeLocks::default()),
        Arc::clone(&harnesses),
    );
    let app = super::router(
        harnessd,
        harnesses,
        MacroAuthorizationState::new(Arc::new(authorization)),
        hosted_runtimes_core::rollout::ComputerRollout::new(flags),
        fleet_attachment,
        &tasks,
    );
    (app, transport, tasks)
}

async fn computer_route_access(
    enabled: bool,
    only_route: Option<&str>,
    fleet_attachment: FleetAttachment,
) {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use harness_id::HarnessId;
    use tower::ServiceExt as _;

    let shutdown = tokio_util::sync::CancellationToken::new();
    let (app, transport, tasks) = claude_routes(enabled, fleet_attachment, None);
    let mode_url = format!("/harnesses/{}/claude-mode", HarnessId::TEST_A);
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(&mode_url)
                .header("authorization", "Bearer owner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.status(),
        if !enabled {
            StatusCode::FORBIDDEN
        } else if fleet_attachment == FleetAttachment::Detached {
            StatusCode::SERVICE_UNAVAILABLE
        } else {
            StatusCode::OK
        }
    );
    if enabled && fleet_attachment == FleetAttachment::Attached {
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(
                &to_bytes(response.into_body(), 4096).await.unwrap()
            )
            .unwrap(),
            serde_json::json!({
                "mode": "own_account",
                "account": {
                    "signedInBy": "macro|owner@example.com",
                    "signedInAt": "2026-01-02T00:00:00Z",
                    "expiresAt": null,
                },
            })
        );
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server_shutdown = shutdown.clone();
    let server_app = app.clone();
    tasks.spawn(async move {
        axum::serve(listener, server_app)
            .with_graceful_shutdown(server_shutdown.cancelled_owned())
            .await
            .unwrap();
    });
    let client = reqwest::Client::new();

    for (method, suffix, body) in [
        ("GET", "claude-mode", ""),
        ("POST", "claude-sign-in", ""),
        ("POST", "claude-sign-in/complete", r#"{"code":"test-code"}"#),
        ("POST", "claude-sign-out", ""),
    ] {
        if only_route.is_some_and(|route| route != suffix) {
            continue;
        }
        let response = client
            .request(
                method.parse().unwrap(),
                format!("http://{address}/harnesses/{}/{suffix}", HarnessId::TEST_A),
            )
            .header(
                "authorization",
                if enabled {
                    "Bearer other"
                } else {
                    "Bearer owner"
                },
            )
            .header("connection", "upgrade")
            .header("upgrade", "websocket")
            .header("sec-websocket-version", "13")
            .header("sec-websocket-key", "AAAAAAAAAAAAAAAAAAAAAA==")
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN, "{suffix}");
        if enabled && fleet_attachment == FleetAttachment::Detached {
            let response = client
                .request(
                    method.parse().unwrap(),
                    format!("http://{address}/harnesses/{}/{suffix}", HarnessId::TEST_A),
                )
                .bearer_auth("owner")
                .header("connection", "upgrade")
                .header("upgrade", "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", "AAAAAAAAAAAAAAAAAAAAAA==")
                .header("content-type", "application/json")
                .body(body)
                .send()
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::SERVICE_UNAVAILABLE,
                "{suffix}"
            );
            assert_eq!(
                response.json::<serde_json::Value>().await.unwrap(),
                serde_json::json!({"message": "computers are not available"}),
                "{suffix}"
            );
        }
    }
    let anonymous = app
        .oneshot(
            Request::builder()
                .uri(&mode_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    // Every request above was refused before reaching the computer.
    assert!(transport.requests.lock().unwrap().is_empty());
    shutdown.cancel();
    tasks.close();
    tasks.wait().await;
}

/// An agent teammate runs on Macro's model access: no route signs its
/// computer in to Claude, out of it, or reads a Claude mode for it.
#[tokio::test]
async fn an_agent_teammates_computer_has_no_claude_sign_in() {
    use axum::{body::Body, http::Request, http::StatusCode};
    use harness_id::HarnessId;
    use tower::ServiceExt as _;

    let (app, transport, _tasks) = claude_routes(
        true,
        FleetAttachment::Attached,
        Some("macro|agent@example.com"),
    );
    for (method, suffix, body) in [
        ("GET", "claude-mode", ""),
        ("POST", "claude-sign-in", ""),
        ("POST", "claude-sign-in/complete", r#"{"code":"test-code"}"#),
        ("POST", "claude-sign-out", ""),
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(format!("/harnesses/{}/{suffix}", HarnessId::TEST_A))
                    .header("authorization", "Bearer owner")
                    .header("content-type", "application/json")
                    .body(Body::from(body))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "{suffix}");
    }
    assert!(transport.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn computer_invalid_code_is_a_typed_retryable_response() {
    use axum::response::IntoResponse as _;
    let answer = serde_json::from_value(
        serde_json::json!({"result": "error", "agent": "claude", "kind": "invalid_code"}),
    )
    .unwrap();
    let response = super::ComputerRouteError::from_answer(answer).into_response();
    assert_eq!(
        response.status(),
        axum::http::StatusCode::UNPROCESSABLE_ENTITY
    );
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
        serde_json::json!({
            "code": "invalid_code",
            "message": "That code didn't work — sign in again to get a new one"
        })
    );
}

/// Status and body `code` of a route error, as the web client reads them.
async fn status_and_code(
    error: super::ComputerRouteError,
) -> (axum::http::StatusCode, Option<String>) {
    use axum::response::IntoResponse as _;
    let response = error.into_response();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1024)
        .await
        .unwrap();
    let body: serde_json::Value = serde_json::from_slice(&body).unwrap();
    (status, body["code"].as_str().map(str::to_owned))
}

fn harnessd_error(kind: &str) -> super::ComputerRouteError {
    super::ComputerRouteError::from_answer(
        serde_json::from_value(
            serde_json::json!({"result": "error", "agent": "claude", "kind": kind}),
        )
        .unwrap(),
    )
}

/// A sign-in that is gone (too old, replaced, cancelled, harnessd restarted)
/// is told apart from a busy or unreachable computer, so the dialog offers a
/// new link instead of "try again shortly" forever.
#[tokio::test]
async fn sign_in_failures_carry_the_code_that_says_how_to_recover() {
    use axum::http::StatusCode;
    let expired = (StatusCode::GONE, Some("sign_in_expired".to_owned()));
    assert_eq!(
        status_and_code(harnessd_error("no_pending_sign_in")).await,
        expired
    );
    assert_eq!(status_and_code(harnessd_error("cancelled")).await, expired);
    assert_eq!(
        status_and_code(harnessd_error("malformed_code")).await,
        (StatusCode::BAD_REQUEST, Some("malformed_code".to_owned()))
    );
    assert_eq!(
        status_and_code(harnessd_error("unavailable")).await,
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Some("computer_unreachable".to_owned())
        )
    );
    assert_eq!(
        status_and_code(super::ComputerRouteError::from(
            super::super::harnessd::HarnessdError::Unreachable("refused".to_owned())
        ))
        .await,
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Some("computer_unreachable".to_owned())
        )
    );
    assert_eq!(
        status_and_code(super::ComputerRouteError::from(
            super::super::harnessd::HarnessdError::Busy
        ))
        .await,
        (StatusCode::CONFLICT, Some("computer_busy".to_owned()))
    );
    // A throttled computer is as busy as a held one: retry, not start over.
    assert_eq!(
        status_and_code(super::ComputerRouteError::from(
            harnesses_core::ports::HarnessError::Throttled
        ))
        .await,
        (StatusCode::CONFLICT, Some("computer_busy".to_owned()))
    );
    // harnessd's own timeout waiting on the CLI has already ended the
    // sign-in: a new one is needed, so it reads as expired.
    assert_eq!(status_and_code(harnessd_error("timeout")).await, expired);
    // This service giving up on harnessd may leave the computer still
    // signing in: the code can be sent again.
    assert_eq!(
        status_and_code(super::ComputerRouteError::from(
            super::super::harnessd::HarnessdError::Timeout
        ))
        .await,
        (StatusCode::GATEWAY_TIMEOUT, None)
    );
}

/// Both refusals are 403s, but only the rollout one clears without the
/// caller's rights changing, so the web client must tell them apart.
#[tokio::test]
async fn a_refusal_says_whether_the_rollout_or_the_callers_rights_stopped_it() {
    use axum::http::StatusCode;
    assert_eq!(
        status_and_code(super::ComputerRouteError::RolloutDisabled).await,
        (StatusCode::FORBIDDEN, Some("rollout_disabled".to_owned()))
    );
    assert_eq!(
        status_and_code(super::ComputerRouteError::from(
            harnesses_core::ports::HarnessError::Unauthorized
        ))
        .await,
        (StatusCode::FORBIDDEN, None)
    );
}

#[tokio::test]
async fn a_completion_whose_caller_left_still_records_its_signer() {
    use harness_id::HarnessId;
    use harnessd_protocol::{AgentProvider, ClaudeAccount, Request, Response};
    use std::sync::{Arc, Mutex};

    let changes = Arc::new(Mutex::new(Vec::new()));
    let transport = Arc::new(
        crate::computers::harnessd::fakes::FakeHarnessd::new(|_| Response::SignedIn {
            agent: AgentProvider::Claude,
            claude: Some(ClaudeAccount {
                credential_id: "sha256:0123456789abcdef0123456789abcdef".to_owned(),
                expires_at: None,
            }),
        })
        .holding_complete(),
    );
    let harnesses = Arc::new(crate::computers::harnessd::fakes::recording_harnesses(
        Arc::clone(&changes),
    ));
    let harnessd = crate::computers::harnessd::Harnessd::new(
        transport.clone(),
        Arc::new(crate::computers::harnessd::fakes::FakeLocks::default()),
        Arc::clone(&harnesses),
    );
    let cleanup = tokio_util::task::TaskTracker::new();
    let state = super::ClaudeAccessState {
        harnesses,
        harnessd: harnessd.clone(),
        rollout: hosted_runtimes_core::rollout::ComputerRollout::new(
            feature_flags_core::fake::FakeFeatureFlags::default(),
        ),
        fleet_attachment: FleetAttachment::Attached,
        cleanup: cleanup.clone(),
        authorization_state: macro_authorization_inbound::MacroAuthorizationState::new(
            Arc::new(()),
        ),
    };
    let signer =
        macro_user_id::user_id::MacroUserIdStr::try_from("macro|owner@example.com".to_owned())
            .unwrap();
    let computer = computer_id::ComputerId::new_from_uuid(uuid::Uuid::from_u128(1));

    let request = tokio::spawn({
        let signer = signer.clone();
        async move {
            state
                .run(
                    HarnessId::TEST_A,
                    computer,
                    Request::SignInComplete {
                        agent: AgentProvider::Claude,
                        code: "abc#def".to_owned(),
                    },
                    Some(signer),
                )
                .await
        }
    });
    transport.complete_started.notified().await;
    request.abort();
    // harnessd answers the completion only after the caller left.
    transport.release_complete();
    cleanup.close();
    cleanup.wait().await;

    assert_eq!(
        *changes.lock().unwrap(),
        vec![(
            HarnessId::TEST_A,
            harnesses_core::account_logins::AccountLoginChange::SignedIn {
                provider: AgentProvider::Claude,
                account: harnesses_core::account_logins::ProviderAccountIdentity {
                    external_account_id: "sha256:0123456789abcdef0123456789abcdef".to_owned(),
                },
                expires_at: None,
                signed_in_by: Some(signer),
            }
        )]
    );
}

#[test]
fn only_claudes_own_https_sign_in_links_are_handed_out() {
    let real = "https://claude.com/cai/oauth/authorize?code=true&client_id=9d1c250a-e61b-44d9-88ed-5944d1962f5e&response_type=code&scope=user%3Ainference&state=abc";
    assert_eq!(super::trusted_sign_in_url(real).unwrap(), real);
    assert!(super::trusted_sign_in_url("https://claude.ai/oauth/authorize?state=abc").is_ok());

    for untrusted in [
        "javascript:alert(1)",
        "http://claude.com/cai/oauth/authorize?state=abc",
        "https://claude.com.evil.test/cai/oauth/authorize?state=abc",
        "https://evil.test/cai/oauth/authorize?state=abc",
        "https://claude.com/somewhere/else",
        "https://claude.com/evil/oauth/authorize?state=abc",
        "https://claude.ai/x/cai/oauth/authorize?state=abc",
        "not a url",
    ] {
        assert!(
            matches!(
                super::trusted_sign_in_url(untrusted),
                Err(super::ComputerRouteError::UntrustedSignInUrl)
            ),
            "{untrusted}"
        );
    }
}

/// Claude sign-in on a computer is for its team's admins: another admin may
/// start it, and the buyer may not once they left the team.
#[tokio::test]
async fn claude_sign_in_follows_the_computer_teams_admins_not_its_buyer() {
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use harness_id::HarnessId;
    use std::sync::Arc;
    use tower::ServiceExt as _;
    use {
        harnesses_core::models::ClaudeMode, harnesses_core::models::Harness,
        harnesses_core::models::HarnessAccess, harnesses_core::models::HarnessOwner,
        harnesses_core::ports::MockComputerTeamAgents, harnesses_core::ports::MockHarnessRepo,
        harnesses_core::service::HarnessServiceImpl,
    };
    use {
        macro_authorization_core::models::InternalAuthConfig,
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::NoUserApiKeyAuthorizer,
        macro_authorization_core::service::MacroAuthorizationServiceImpl,
        macro_authorization_inbound::MacroAuthorizationState,
    };

    let mut repo = MockHarnessRepo::new();
    repo.expect_get_harness().returning(|id| {
        Box::pin(async move {
            Ok(Some(Harness {
                id,
                kind: "macrod".to_owned(),
                name: "Computer".to_owned(),
                // "owner" bought it, then left the team.
                owner: HarnessOwner::User {
                    user_id: "macro|owner@example.com".to_owned(),
                },
                created_by: "macro|owner@example.com".to_owned(),
                created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                updated_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                allow_permission_bypass: true,
                access: Default::default(),
                shared_team_ids: vec![uuid::Uuid::from_u128(7)],
                connected: true,
                last_connected_at: None,
                computer_id: Some(computer_id::ComputerId::new_from_uuid(
                    uuid::Uuid::from_u128(1),
                )),
                team_agent_user_id: None,
                claude_mode: ClaudeMode::MacroCredits,
            }))
        })
    });
    // "other" is an admin of the computer's team.
    repo.expect_harness_access().returning(|_, caller| {
        Box::pin(async move {
            Ok(match caller.as_ref() {
                "macro|other@example.com" => HarnessAccess::Owner,
                _ => HarnessAccess::None,
            })
        })
    });
    repo.expect_user_owns_team()
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let authorization = MacroAuthorizationServiceImpl::new(
        TestIdentity,
        InternalAuthConfig {
            api_key: "test-internal-key".to_owned(),
            default_user_id: None,
        },
        NoBotAuthorizer,
        NoUserApiKeyAuthorizer,
    );
    let mut flags = feature_flags_core::fake::FakeFeatureFlags::default();
    for user in ["macro|owner@example.com", "macro|other@example.com"] {
        flags.set(
            macro_user_id::user_id::MacroUserIdStr::try_from(user.to_owned()).unwrap(),
            Ok(feature_flags_core::FlagSnapshot::new([(
                feature_flags_core::flags::ENABLE_MACRO_COMPUTERS.into(),
                feature_flags_core::FlagValue::Boolean(true),
            )])),
        );
    }
    let mut team_agents = MockComputerTeamAgents::new();
    team_agents
        .expect_team_agents_of()
        .returning(|_| Box::pin(async { Ok(Default::default()) }));
    let harnesses = Arc::new(HarnessServiceImpl::new(repo, team_agents));
    let transport = Arc::new(crate::computers::harnessd::fakes::FakeHarnessd::new(|_| {
        harnessd_protocol::Response::SignInStarted {
            agent: harnessd_protocol::AgentProvider::Claude,
            url: "https://claude.com/cai/oauth/authorize?code=true&client_id=test".to_owned(),
        }
    }));
    let harnessd = crate::computers::harnessd::Harnessd::new(
        transport.clone(),
        Arc::new(crate::computers::harnessd::fakes::FakeLocks::default()),
        Arc::clone(&harnesses),
    );
    let tasks = tokio_util::task::TaskTracker::new();
    let app = super::router(
        harnessd,
        harnesses,
        MacroAuthorizationState::new(Arc::new(authorization)),
        hosted_runtimes_core::rollout::ComputerRollout::new(flags),
        FleetAttachment::Attached,
        &tasks,
    );
    let sign_in = |bearer: &str| {
        Request::builder()
            .method("POST")
            .uri(format!("/harnesses/{}/claude-sign-in", HarnessId::TEST_A))
            .header("authorization", format!("Bearer {bearer}"))
            .body(Body::empty())
            .unwrap()
    };

    let admin = app.clone().oneshot(sign_in("other")).await.unwrap();
    assert_eq!(admin.status(), StatusCode::OK);
    let reached = transport.requests.lock().unwrap().len();
    assert!(reached > 0);
    let buyer = app.oneshot(sign_in("owner")).await.unwrap();
    assert_eq!(buyer.status(), StatusCode::FORBIDDEN);
    // The buyer's request never reached the computer.
    assert_eq!(transport.requests.lock().unwrap().len(), reached);
    tasks.close();
    tasks.wait().await;
}

#[test]
fn the_pasted_code_never_reaches_debug_output() {
    let body = super::ClaudeSignInComplete {
        code: "abc#def".to_owned(),
    };
    let shown = format!("{body:?}");
    assert!(!shown.contains("abc#def"), "{shown}");
}
