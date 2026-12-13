use axum::http::HeaderValue;
use chrono::Utc;

use super::*;
use harnesses_core::models::{ClaudeMode, HarnessOwner};

fn harness(connected: bool) -> Harness {
    Harness {
        id: HarnessId::TEST_A,
        allow_permission_bypass: false,
        kind: "macrod".to_owned(),
        name: "desk".to_owned(),
        owner: HarnessOwner::User {
            user_id: "macro|owner@example.com".to_owned(),
        },
        access: harnesses_core::models::HarnessAccess::None,
        shared_team_ids: Vec::new(),
        created_by: "macro|owner@example.com".to_owned(),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        connected,
        last_connected_at: None,
        computer_id: None,
        team_agent_user_id: None,
        claude_mode: ClaudeMode::MacroCredits,
    }
}

#[test]
fn only_a_daemon_holding_a_connection_can_disagree_with_offline() {
    let mut holding = HeaderMap::new();
    holding.insert(RUNTIME_CONNECTED_HEADER, HeaderValue::from_static("true"));

    assert!(runtime_presence_disagrees(&holding, &harness(false)));
    assert!(!runtime_presence_disagrees(&holding, &harness(true)));
    assert!(!runtime_presence_disagrees(
        &HeaderMap::new(),
        &harness(false)
    ));
}

mod approve_pairing_route {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use harnesses_core::ports::MockHarnessService;
    use macro_user_id::user_id::MacroUserIdStr;
    use rootcause::Report;
    use tower::ServiceExt;
    use {
        macro_authorization_core::models::AccountManagerCredential,
        macro_authorization_core::models::AuthorizedUserApiKey,
        macro_authorization_core::models::CredentialOrigin,
        macro_authorization_core::models::InternalAuthConfig,
        macro_authorization_core::models::MacroAuthorizationError,
        macro_authorization_core::models::ValidatedCredential,
        macro_authorization_core::models::ValidatedIdentity,
        macro_authorization_core::ports::JwtValidator,
        macro_authorization_core::ports::NoBotAuthorizer,
        macro_authorization_core::ports::UserApiKeyAuthorizer,
        macro_authorization_core::service::MacroAuthorizationServiceImpl,
        macro_authorization_inbound::MacroAuthorizationState,
    };

    const PERSON: &str = "macro|owner@example.com";

    /// A bearer `agent:` or `routine:` stands for a Macro API JWT signed for
    /// an agent or a routine run; any other bearer is a person's session.
    #[derive(Clone)]
    struct Validator;

    impl JwtValidator for Validator {
        fn validate_credential(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            let agent = jwt.strip_prefix("agent:");
            let routine = jwt.strip_prefix("routine:");
            let user_id = agent.or(routine).unwrap_or(jwt);
            Ok(ValidatedCredential {
                origin: if user_id == jwt {
                    CredentialOrigin::Session
                } else {
                    CredentialOrigin::MacroApiJwt
                },
                identity: ValidatedIdentity {
                    agent_id: agent.map(|_| bot_id::MACRO_AI_BOT_ID),
                    agent_via: None,
                    routine_id: routine.map(|_| uuid::Uuid::nil()),
                    artifact_id: None,
                    user_id: user_id.to_owned(),
                    fusion_user_id: "fusion-user".to_owned(),
                    organization_id: None,
                    permissions: None,
                },
            })
        }
    }

    /// An account manager's key for [`PERSON`]'s account.
    const MANAGER_KEY: &str = "mak_manager";
    /// [`PERSON`]'s own API key.
    const OWN_KEY: &str = "mak_own";

    /// Admits [`MANAGER_KEY`] and [`OWN_KEY`], both acting as [`PERSON`].
    #[derive(Clone)]
    struct Keys;

    impl UserApiKeyAuthorizer for Keys {
        async fn authorize_user_api_key(
            &self,
            api_key: &str,
        ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
            let account_manager = match api_key {
                OWN_KEY => None,
                MANAGER_KEY => Some(AccountManagerCredential {
                    grant_id: uuid::Uuid::nil(),
                    manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com").unwrap(),
                    via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
                _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            };
            Ok(AuthorizedUserApiKey {
                user_context: model_user::UserContext {
                    user_id: PERSON.to_owned(),
                    fusion_user_id: "fusion-user".to_owned(),
                    permissions: None,
                    organization_id: None,
                },
                account_manager,
            })
        }
    }

    fn router(service: MockHarnessService) -> axum::Router {
        let authorization =
            MacroAuthorizationState::new(Arc::new(MacroAuthorizationServiceImpl::new(
                Validator,
                InternalAuthConfig {
                    api_key: "test-internal-key".to_owned(),
                    default_user_id: None,
                },
                NoBotAuthorizer,
                Keys,
            )));
        harnesses_router(HarnessesRouterState::new(service, authorization))
    }

    fn approve(bearer: &str) -> Request<Body> {
        Request::post("/harness-pairings/ABCD-1234/approve")
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap()
    }

    /// Approving lets the daemon claim a long-lived harness token, so only a
    /// person approves: a program's signed agent or routine claim refuses it
    /// even without the code-mode header.
    #[tokio::test]
    async fn a_program_cannot_approve_a_pairing() {
        let mut header_only = approve(PERSON);
        header_only.headers_mut().insert(
            macro_authorization_inbound::CODE_EXECUTION_HEADER,
            HeaderValue::from_static("1"),
        );
        for (program, request) in [
            ("an agent run", approve(&format!("agent:{PERSON}"))),
            (
                "an owner-identity routine run",
                approve(&format!("routine:{PERSON}")),
            ),
            ("the code-mode runtime", header_only),
        ] {
            let mut service = MockHarnessService::new();
            service.expect_approve_pairing().never();

            let response = router(service).oneshot(request).await.unwrap();

            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{program}");
        }
    }

    #[tokio::test]
    async fn a_person_approves_a_pairing() {
        let mut service = MockHarnessService::new();
        service
            .expect_approve_pairing()
            .times(1)
            .returning(|_, _, _| Box::pin(async { Ok(harness(false)) }));

        let response = router(service).oneshot(approve(PERSON)).await.unwrap();

        assert_eq!(response.status(), StatusCode::OK);
    }

    /// The harness's settings outlast the manager's access, and turning on
    /// `allow_permission_bypass` lets agents run unchecked on the person's
    /// computer: an account manager's key may not patch a harness, while the
    /// person's session and own key may.
    #[tokio::test]
    async fn an_account_managers_key_cannot_patch_a_harness() {
        let patch = |header: &str, value: &str| {
            Request::patch(format!("/harnesses/{}", HarnessId::TEST_A))
                .header(header, value)
                .header("content-type", "application/json")
                .body(Body::from(r#"{"allow_permission_bypass":true}"#))
                .unwrap()
        };

        let mut service = MockHarnessService::new();
        service.expect_patch_harness().never();
        let response = router(service)
            .oneshot(patch("x-macro-user-api-key", MANAGER_KEY))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), 1 << 16)
            .await
            .unwrap();
        assert!(
            String::from_utf8_lossy(&body)
                .contains(macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL)
        );

        for (header, value) in [
            ("x-macro-user-api-key", OWN_KEY.to_owned()),
            ("authorization", format!("Bearer {PERSON}")),
        ] {
            let mut service = MockHarnessService::new();
            service
                .expect_patch_harness()
                .times(1)
                .returning(|_, _, _, _| Box::pin(async { Ok(harness(true)) }));
            let response = router(service)
                .oneshot(patch(header, &value))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{header}");
        }
    }

    fn patch_bypass(header: &str, value: &str) -> Request<Body> {
        Request::patch(format!("/harnesses/{}", HarnessId::TEST_A))
            .header(header, value)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"allow_permission_bypass":true}"#))
            .unwrap()
    }

    /// Only a person's own session in the app counts as in person; an API
    /// key, a program's credential or the code-mode runtime reach the
    /// service as a program, which may not turn the bypass on.
    #[tokio::test]
    async fn a_patch_says_whether_a_person_sent_it_in_the_app() {
        let mut code_mode = patch_bypass("authorization", &format!("Bearer {PERSON}"));
        code_mode.headers_mut().insert(
            macro_authorization_inbound::CODE_EXECUTION_HEADER,
            HeaderValue::from_static("1"),
        );
        for (who, request, expected) in [
            (
                "the person's session",
                patch_bypass("authorization", &format!("Bearer {PERSON}")),
                CallerPresence::InApp,
            ),
            (
                "the person's API key",
                patch_bypass("x-macro-user-api-key", OWN_KEY),
                CallerPresence::Program,
            ),
            (
                "an agent run",
                patch_bypass("authorization", &format!("Bearer agent:{PERSON}")),
                CallerPresence::Program,
            ),
            (
                "an owner-identity routine run",
                patch_bypass("authorization", &format!("Bearer routine:{PERSON}")),
                CallerPresence::Program,
            ),
            ("the code-mode runtime", code_mode, CallerPresence::Program),
        ] {
            let mut service = MockHarnessService::new();
            service
                .expect_patch_harness()
                .withf(move |_, presence, _, _| *presence == expected)
                .times(1)
                .returning(|_, _, _, _| Box::pin(async { Ok(harness(true)) }));
            let response = router(service).oneshot(request).await.unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{who}");
        }
    }

    /// The service's refusal reaches the caller as 403 with its reason.
    #[tokio::test]
    async fn a_refused_bypass_answers_forbidden_with_why() {
        let mut service = MockHarnessService::new();
        service
            .expect_patch_harness()
            .times(1)
            .returning(|_, _, _, _| Box::pin(async { Err(HarnessError::BypassNeedsPersonInApp) }));
        let response = router(service)
            .oneshot(patch_bypass("x-macro-user-api-key", OWN_KEY))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), 1 << 16)
            .await
            .unwrap();
        assert!(String::from_utf8_lossy(&body).contains("signed in to the Macro app"));
    }

    fn approve_with_bypass(header: &str, value: &str) -> Request<Body> {
        Request::post("/harness-pairings/ABCD-1234/approve")
            .header(header, value)
            .header("content-type", "application/json")
            .body(Body::from(r#"{"allow_permission_bypass":true}"#))
            .unwrap()
    }

    /// Approving with the bypass on turns it on, so it takes the person in
    /// the app; their API key may still approve a machine that asks first.
    #[tokio::test]
    async fn approving_with_bypass_takes_the_person_in_the_app() {
        let mut service = MockHarnessService::new();
        service.expect_approve_pairing().never();
        let response = router(service)
            .oneshot(approve_with_bypass("x-macro-user-api-key", OWN_KEY))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);

        let mut service = MockHarnessService::new();
        service
            .expect_approve_pairing()
            .times(1)
            .returning(|_, _, _| Box::pin(async { Ok(harness(false)) }));
        let without_bypass = Request::post("/harness-pairings/ABCD-1234/approve")
            .header("x-macro-user-api-key", OWN_KEY)
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap();
        let response = router(service).oneshot(without_bypass).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);

        let mut service = MockHarnessService::new();
        service
            .expect_approve_pairing()
            .times(1)
            .returning(|_, _, _| Box::pin(async { Ok(harness(true)) }));
        let response = router(service)
            .oneshot(approve_with_bypass(
                "authorization",
                &format!("Bearer {PERSON}"),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}
