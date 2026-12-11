use axum::http::StatusCode;
use axum::response::IntoResponse;

use call_core::models::CallError;
use {entity_access_core::models::AccessLevel, entity_access_core::models::EntityPermission};

use super::DeclineCallPermission;

#[test]
fn meeting_join_schema_preserves_optional_sdk_body() {
    use utoipa::OpenApi;

    #[derive(OpenApi)]
    #[openapi(paths(super::meetings::join))]
    struct Api;

    let schema = serde_json::to_value(Api::openapi()).unwrap();
    assert_eq!(
        schema["paths"]["/call/meetings/join/{token}"]["post"]["requestBody"],
        serde_json::json!({
            "content": {
                "application/json": {
                    "schema": { "$ref": "#/components/schemas/JoinCallRequest" }
                }
            }
        })
    );
}

#[test]
fn maps_domain_errors_to_status_codes() {
    let cases = [
        (
            CallError::NotFound("call".to_string()),
            StatusCode::NOT_FOUND,
        ),
        (CallError::NotInCall, StatusCode::BAD_REQUEST),
        (CallError::Ended, StatusCode::GONE),
        (CallError::InOtherCall, StatusCode::CONFLICT),
        (CallError::AlreadyConnected, StatusCode::CONFLICT),
        (CallError::RateLimited, StatusCode::TOO_MANY_REQUESTS),
        (
            CallError::AlreadyInCall("channel".to_string()),
            StatusCode::CONFLICT,
        ),
        (CallError::Auth, StatusCode::UNAUTHORIZED),
        (
            CallError::InvalidRequest("view only".to_string()),
            StatusCode::BAD_REQUEST,
        ),
        // Team sharing by anyone but the call's creator.
        (
            CallError::Forbidden("not the creator".to_string()),
            StatusCode::FORBIDDEN,
        ),
        // Stale team-share facts: reload and retry.
        (
            CallError::Conflict("stale".to_string()),
            StatusCode::CONFLICT,
        ),
        (
            CallError::Internal(anyhow::anyhow!("boom")),
            StatusCode::INTERNAL_SERVER_ERROR,
        ),
    ];

    for (error, status) in cases {
        let description = format!("{error:?}");
        assert_eq!(
            super::CallHttpError::from(error).into_response().status(),
            status,
            "{description}"
        );
    }
}

#[test]
fn token_routes_refuse_a_program_by_its_signed_claims() {
    use macro_authorization_core::models::CredentialAttribution;
    let browser = axum::http::HeaderMap::new();
    for program in [
        CredentialAttribution::Agent,
        CredentialAttribution::Routine,
        CredentialAttribution::AccountManager,
    ] {
        assert!(
            matches!(
                super::refuse_program_token(program, &browser),
                Err(CallError::Forbidden(_))
            ),
            "{program:?}"
        );
    }
    assert!(super::refuse_program_token(CredentialAttribution::Person, &browser).is_ok());
}

/// A manager's credential joins a meeting as a program, never as the person.
#[test]
fn an_account_manager_credential_is_a_program_credential() {
    use macro_authorization_core::models::{AccountManagerCredential, CredentialOrigin};
    assert!(super::credential_is_program(
        &CredentialOrigin::AccountManager(AccountManagerCredential {
            grant_id: uuid::Uuid::nil(),
            manager_user_id: macro_user_id::user_id::MacroUserIdStr::try_from(
                "macro|agent@example.com".to_owned()
            )
            .unwrap(),
            via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
            scopes: macro_authorization_core::models::ScopeSet::ALL,
        })
    ));
    assert!(!super::credential_is_program(&CredentialOrigin::Session));
}

#[test]
fn token_routes_refuse_code_execution_header() {
    let mut headers = axum::http::HeaderMap::new();
    headers.insert(
        macro_authorization_inbound::CODE_EXECUTION_HEADER,
        "1".parse().unwrap(),
    );
    assert!(matches!(
        super::refuse_code_execution_token(&headers),
        Err(CallError::Forbidden(_))
    ));
    assert!(matches!(
        super::refuse_program_token(
            macro_authorization_core::models::CredentialAttribution::Person,
            &headers
        ),
        Err(CallError::Forbidden(_))
    ));
}

/// The entity-access service resolves a call to an access level, never a
/// channel role, so the decline route must accept a plain viewer.
#[test]
fn decline_accepts_the_permission_call_access_resolves_to() {
    let viewer = EntityPermission::AccessLevel {
        access_level: AccessLevel::View,
    };
    assert!(viewer.satisfies::<DeclineCallPermission>());
}

mod public_routes {
    use std::sync::Arc;
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;
    use {
        rate_limit_core::RateLimitConfig, rate_limit_core::RateLimitExceeded,
        rate_limit_core::RateLimitKey, rate_limit_core::RateLimitService,
    };
    use {rate_limit_core::models::RateLimitOk, rate_limit_core::models::RateLimitResult};

    use crate::axum_router::{WebhookRouterState, webhook_router};
    use call_core::ports::MockCallService;

    /// Deterministic limiter: `allow` decides every check; nothing is counted.
    #[derive(Clone)]
    struct StubRateLimiter {
        allow: bool,
    }

    impl RateLimitService for StubRateLimiter {
        async fn check_rate_limit(
            &self,
            key: RateLimitKey,
            config: RateLimitConfig,
        ) -> Result<RateLimitResult, rootcause::Report> {
            Ok(if self.allow {
                Ok(RateLimitOk::new_testing_value(1, key, config))
            } else {
                Err(RateLimitExceeded {
                    current_count: 121,
                    max_count: 120,
                    retry_after: Duration::from_secs(30),
                })
            })
        }

        async fn rollback_ticket(&self, _ticket: RateLimitOk) -> Result<(), rootcause::Report> {
            Ok(())
        }
    }

    /// A service with no expectations: any call panics the test, proving the
    /// route rejected the request at the boundary.
    fn untouched_service_router(allow: bool) -> axum::Router {
        webhook_router(
            WebhookRouterState::new(Arc::new(MockCallService::new())),
            StubRateLimiter { allow },
        )
    }

    fn request(method: &str, uri: &str) -> Request<Body> {
        Request::builder()
            .method(method)
            .uri(uri)
            .header("x-forwarded-for", "203.0.113.9")
            .header("content-type", "application/json")
            .body(Body::from("{\"displayName\":\"Ada\"}"))
            .unwrap()
    }

    #[tokio::test]
    async fn malformed_tokens_are_rejected_without_touching_the_service() {
        for (method, uri) in [
            ("GET", "/join/not-a-token"),
            ("GET", "/join/not-a-token/participants"),
            ("POST", "/join/not-a-token"),
            // Right length, wrong alphabet.
            ("GET", &format!("/join/{}", "g".repeat(64))[..]),
        ] {
            let response = untouched_service_router(true)
                .oneshot(request(method, uri))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NOT_FOUND, "{method} {uri}");
        }
        // Leave authenticates the bearer before parsing the token, so a
        // malformed token with a bearer present still 404s service-free.
        let mut with_bearer = request("POST", "/join/not-a-token/leave");
        with_bearer
            .headers_mut()
            .insert("authorization", "Bearer bogus".parse().unwrap());
        let response = untouched_service_router(true)
            .oneshot(with_bearer)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn exhausted_ip_budget_returns_429_before_any_token_handling() {
        let valid_token = "a".repeat(64);
        for (method, uri) in [
            ("GET", format!("/join/{valid_token}")),
            ("GET", format!("/join/{valid_token}/participants")),
            ("POST", format!("/join/{valid_token}")),
            ("POST", format!("/join/{valid_token}/leave")),
        ] {
            let response = untouched_service_router(false)
                .oneshot(request(method, &uri))
                .await
                .unwrap();
            assert_eq!(
                response.status(),
                StatusCode::TOO_MANY_REQUESTS,
                "{method} {uri}"
            );
        }
    }

    #[tokio::test]
    async fn a_second_forwarded_for_line_is_refused_before_the_ip_budget() {
        // The caller's own X-Forwarded-For line must not pick the address
        // the per-IP budget counts, so the request is refused outright.
        let mut req = request("GET", &format!("/join/{}", "a".repeat(64)));
        req.headers_mut()
            .append("x-forwarded-for", "198.51.100.7".parse().unwrap());
        let response = untouched_service_router(true).oneshot(req).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn leave_requires_a_bearer_token() {
        let response = untouched_service_router(true)
            .oneshot(request("POST", &format!("/join/{}/leave", "a".repeat(64))))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn livekit_routes_share_no_budget_with_anonymous_traffic() {
        // The exhausted limiter must not affect the LiveKit-authenticated
        // webhook route; it fails on its own signature check instead.
        let mut service = MockCallService::new();
        service
            .expect_process_webhook_event()
            .times(1)
            .returning(|_, _| Box::pin(async { Err(call_core::models::CallError::Auth) }));
        let router = webhook_router(
            WebhookRouterState::new(Arc::new(service)),
            StubRateLimiter { allow: false },
        );
        let mut webhook_request = request("POST", "/webhook");
        webhook_request
            .headers_mut()
            .insert("authorization", "Bearer not-livekit".parse().unwrap());
        let response = router.oneshot(webhook_request).await.unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
}

#[cfg(test)]
mod authenticated_join_routes {
    use std::sync::Arc;

    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use entity_access_core::ports::NoOpEntityAccessService;
    use model_user::UserContext;
    use rootcause::Report;
    use tower::ServiceExt;
    use uuid::Uuid;
    use {
        macro_authorization_core::models::CredentialOrigin,
        macro_authorization_core::models::InternalIdentityClaims,
        macro_authorization_core::models::MacroAuthorizationError,
        macro_authorization_core::models::ValidatedCredential,
        macro_authorization_core::ports::MacroAuthorizationService,
        macro_authorization_inbound::MacroAuthorizationState,
    };

    use crate::axum_router::{CallRouterState, call_router};
    use call_core::{
        models::{CallError, CallTokenResponse},
        ports::MockCallService,
    };

    #[derive(Clone)]
    struct Auth;

    impl MacroAuthorizationService for Auth {
        async fn authorize(
            &self,
            jwt: &str,
        ) -> Result<UserContext, Report<MacroAuthorizationError>> {
            let user_id = match jwt {
                "member" | "program" | "api-jwt" | "agent-session" | "agent-jwt" | "routine" => {
                    "macro|member@example.com"
                }
                "viewer" => "macro|viewer@example.com",
                _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            };
            Ok(UserContext {
                user_id: user_id.to_string(),
                fusion_user_id: "00000000-0000-0000-0000-000000000001".to_string(),
                permissions: None,
                organization_id: None,
            })
        }

        async fn authorize_identity(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            self.authorize(jwt).await.map(|context| {
                let mut credential = ValidatedCredential::session(context);
                match jwt {
                    "program" => credential.origin = CredentialOrigin::UserApiKey,
                    "api-jwt" => credential.origin = CredentialOrigin::MacroApiJwt,
                    "agent-session" => {
                        credential.identity.agent_id = Some(bot_id::MACRO_NEW_BOT_ID);
                    }
                    // What a code-mode run carries: a Macro API JWT signed for
                    // an agent, or for a routine run as its owner.
                    "agent-jwt" => {
                        credential.origin = CredentialOrigin::MacroApiJwt;
                        credential.identity.agent_id = Some(bot_id::MACRO_AI_BOT_ID);
                    }
                    "routine" => {
                        credential.origin = CredentialOrigin::MacroApiJwt;
                        credential.identity.routine_id = Some(Uuid::nil());
                    }
                    _ => {}
                }
                credential
            })
        }

        async fn authorize_internal(
            &self,
            _key: &str,
            _claims: InternalIdentityClaims,
        ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }
    }

    pub(super) fn router(service: MockCallService) -> axum::Router {
        call_router(CallRouterState::new(
            Arc::new(service),
            Arc::new(NoOpEntityAccessService),
            MacroAuthorizationState::new(Arc::new(Auth)),
        ))
    }

    fn join(call_id: Uuid, actor: &str) -> Request<Body> {
        Request::post(format!("/record/{call_id}/join"))
            .header("authorization", format!("Bearer {actor}"))
            .header("content-type", "application/json")
            .body(Body::from("{}"))
            .unwrap()
    }

    #[tokio::test]
    async fn join_route_admits_programmatic_credentials() {
        for actor in ["program", "api-jwt"] {
            let mut service = MockCallService::new();
            service
                .expect_join_call()
                .times(1)
                .returning(move |_, _, _, credential_is_program| {
                    assert!(credential_is_program);
                    Box::pin(async { Err(CallError::Ended) })
                });

            let response = router(service)
                .oneshot(join(Uuid::now_v7(), actor))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::GONE, "{actor}");
        }
    }

    /// A program can drop the code-execution header with a raw `fetch`; its
    /// credential's signed agent or routine claim still refuses the token.
    #[tokio::test]
    async fn token_routes_refuse_a_programs_signed_credential_without_the_header() {
        for actor in ["agent-jwt", "agent-session", "routine"] {
            // The channel start routes run the same `refuse_program_token`;
            // this router's entity access can't admit a channel, so they are
            // covered by the unit test above.
            let requests = [
                join(Uuid::now_v7(), actor),
                Request::post(format!("/meetings/join/{}", "a".repeat(64)))
                    .header("authorization", format!("Bearer {actor}"))
                    .header("content-type", "application/json")
                    .body(Body::from("{}"))
                    .unwrap(),
            ];
            for request in requests {
                let route = format!("{} {}", request.method(), request.uri());
                let mut service = MockCallService::new();
                service.expect_join_call().never();
                service.expect_start_call().never();
                service.expect_join_meeting().never();
                service.expect_join_meeting_with_options().never();

                let response = call_router(CallRouterState::new(
                    Arc::new(service),
                    Arc::new(NoOpEntityAccessService),
                    MacroAuthorizationState::new(Arc::new(Auth)),
                ))
                .oneshot(request)
                .await
                .unwrap();
                assert_eq!(response.status(), StatusCode::FORBIDDEN, "{actor} {route}");
            }
        }
    }

    #[tokio::test]
    async fn join_route_refuses_code_execution_even_for_a_human_session() {
        let mut service = MockCallService::new();
        service.expect_join_call().never();

        let mut request = join(Uuid::now_v7(), "member");
        request.headers_mut().insert(
            macro_authorization_inbound::CODE_EXECUTION_HEADER,
            "1".parse().unwrap(),
        );
        let response = router(service).oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn join_route_returns_forbidden_for_view_only_access() {
        let call_id = Uuid::now_v7();
        let mut service = MockCallService::new();
        service.expect_join_call().times(1).returning(|_, _, _, _| {
            Box::pin(async {
                Err(CallError::Forbidden(
                    "view access does not admit a participant".to_string(),
                ))
            })
        });

        let response = router(service)
            .oneshot(join(call_id, "viewer"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn join_route_returns_a_token_for_a_human_session() {
        let call_id = Uuid::now_v7();
        let mut service = MockCallService::new();
        service
            .expect_join_call()
            .times(1)
            .returning(move |id, user, request, is_program| {
                assert_eq!(*id, call_id);
                assert_eq!(user.as_ref(), "macro|member@example.com");
                assert!(!request.replace);
                assert!(!is_program);
                Box::pin(async move {
                    Ok(CallTokenResponse {
                        started: false,
                        participant_id: "macro|member@example.com".to_string(),
                        share_token: None,
                        call_id,
                        channel_id: None,
                        token: "test-token".to_string(),
                        room_name: call_id.to_string(),
                        server_url: "wss://example.com".to_string(),
                        recording_enabled: true,
                        consent_required: false,
                        can_stop_recording: false,
                        recording_stopped: false,
                        can_resume_recording: false,
                    })
                })
            });

        let response = router(service)
            .oneshot(join(call_id, "member"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }

    #[tokio::test]
    async fn join_route_returns_gone_for_an_ended_call() {
        let mut service = MockCallService::new();
        service
            .expect_join_call()
            .times(1)
            .returning(|_, _, _, _| Box::pin(async { Err(CallError::Ended) }));
        service.expect_start_call().never();

        let response = router(service)
            .oneshot(join(Uuid::now_v7(), "member"))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::GONE);
    }

    #[tokio::test]
    async fn meeting_join_without_body_uses_app_options_and_person_client() {
        for json_header in [false, true] {
            for actor in ["member", "program"] {
                let call_id = Uuid::now_v7();
                let mut service = MockCallService::new();
                service
                    .expect_join_meeting_with_options()
                    .times(1)
                    .returning(move |_, _, request, is_program, _| {
                        assert!(matches!(
                            request.on_other_call,
                            call_core::models::OnOtherCall::Switch
                        ));
                        assert!(request.replace);
                        assert!(!is_program);
                        Box::pin(async move {
                            Ok(CallTokenResponse {
                                started: false,
                                participant_id: "macro|member@example.com".to_string(),
                                share_token: None,
                                call_id,
                                channel_id: None,
                                token: "test-token".to_string(),
                                room_name: call_id.to_string(),
                                server_url: "wss://example.com".to_string(),
                                recording_enabled: true,
                                consent_required: false,
                                can_stop_recording: false,
                                recording_stopped: false,
                                can_resume_recording: false,
                            })
                        })
                    });

                let mut request = Request::post(format!("/meetings/join/{}", "a".repeat(64)))
                    .header("authorization", format!("Bearer {actor}"));
                if json_header {
                    request = request.header("content-type", "application/json");
                }
                let response = router(service)
                    .oneshot(request.body(Body::empty()).unwrap())
                    .await
                    .unwrap();
                assert_eq!(response.status(), StatusCode::OK);
            }
        }
    }

    #[tokio::test]
    async fn meeting_join_applies_sdk_options() {
        let mut service = MockCallService::new();
        service
            .expect_join_meeting_with_options()
            .times(1)
            .returning(move |_, _, request, is_program, _| {
                assert!(is_program);
                assert!(!request.replace);
                assert!(matches!(
                    request.on_other_call,
                    call_core::models::OnOtherCall::Fail
                ));
                assert_eq!(request.name.as_deref(), Some("SDK participant"));
                Box::pin(async { Err(CallError::NotFound("call".to_string())) })
            });
        let response = router(service)
            .oneshot(
                Request::post(format!("/meetings/join/{}", "a".repeat(64)))
                    .header("authorization", "Bearer program")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"onOtherCall":"fail","replace":false,"name":"SDK participant"}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn meeting_join_rejects_invalid_nonempty_bodies_before_the_service() {
        for (content_type, body, status) in [
            (Some("application/json"), "{", StatusCode::BAD_REQUEST),
            (Some("application/json"), " ", StatusCode::BAD_REQUEST),
            (
                Some("application/json"),
                r#"{"replace":"yes"}"#,
                StatusCode::UNPROCESSABLE_ENTITY,
            ),
            (Some("text/plain"), "{}", StatusCode::UNSUPPORTED_MEDIA_TYPE),
            (None, "{}", StatusCode::UNSUPPORTED_MEDIA_TYPE),
        ] {
            let mut request = Request::post(format!("/meetings/join/{}", "a".repeat(64)))
                .header("authorization", "Bearer member");
            if let Some(content_type) = content_type {
                request = request.header("content-type", content_type);
            }
            let response = router(MockCallService::new())
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), status);
        }
    }

    #[tokio::test]
    async fn meeting_join_keeps_the_configured_body_limit() {
        let response = router(MockCallService::new())
            .layer(axum::extract::DefaultBodyLimit::max(4))
            .oneshot(
                Request::post(format!("/meetings/join/{}", "a".repeat(64)))
                    .header("authorization", "Bearer member")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"replace":true}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    }
}

#[cfg(test)]
mod scoped_edits {
    use std::sync::{Arc, Mutex};

    use agent_attribution::scope::SessionScope;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use entity_access_core::ports::EntityAccessService;
    use macro_user_id::{
        lowercased::Lowercase,
        user_id::{MacroUserId, MacroUserIdStr},
    };
    use model_user::UserContext;
    use rootcause::Report;
    use tower::ServiceExt;
    use uuid::Uuid;
    use {agent_attribution::context::Attribution, agent_attribution::context::scope_attribution};
    use {
        entity_access_core::models::AccessError, entity_access_core::models::AccessLevel,
        entity_access_core::models::BotAccessScope, entity_access_core::models::BotId,
        entity_access_core::models::CallChannelInfo,
        entity_access_core::models::EntityAccessReceipt,
        entity_access_core::models::EntityPermission, entity_access_core::models::EntityType,
        entity_access_core::models::RequiredPermission, entity_access_core::models::TeamRole,
        entity_access_core::models::UserTeamInfo,
    };
    use {
        macro_authorization_core::models::AccountManagerCredential,
        macro_authorization_core::models::AuthorizedUserApiKey,
        macro_authorization_core::models::InternalIdentityClaims,
        macro_authorization_core::models::MacroAuthorizationError,
        macro_authorization_core::models::ValidatedCredential,
        macro_authorization_core::ports::MacroAuthorizationService,
        macro_authorization_inbound::MacroAuthorizationState,
    };

    use crate::axum_router::{CallRouterState, call_router};
    use call_core::ports::MockCallService;

    const OWNER: &str = "macro|owner@example.com";

    #[derive(Clone)]
    struct Auth;

    impl MacroAuthorizationService for Auth {
        async fn authorize(
            &self,
            _jwt: &str,
        ) -> Result<UserContext, Report<MacroAuthorizationError>> {
            Ok(UserContext {
                user_id: OWNER.to_string(),
                fusion_user_id: "00000000-0000-0000-0000-000000000001".to_string(),
                permissions: None,
                organization_id: None,
            })
        }

        async fn authorize_identity(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            self.authorize(jwt).await.map(ValidatedCredential::session)
        }

        async fn authorize_internal(
            &self,
            _key: &str,
            _claims: InternalIdentityClaims,
        ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }

        /// `mak_owner` is the owner's own API key; `mak_manager` an
        /// account manager's key for the owner's account.
        async fn authorize_user_api_key(
            &self,
            api_key: &str,
        ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
            let account_manager = match api_key {
                "mak_owner" => None,
                "mak_manager" => Some(AccountManagerCredential {
                    grant_id: Uuid::nil(),
                    manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com").unwrap(),
                    via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
                _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            };
            Ok(AuthorizedUserApiKey {
                user_context: self.authorize("owner").await?,
                account_manager,
            })
        }
    }

    /// Every call exists and is owned by the caller.
    #[derive(Clone)]
    struct OwnedCalls;

    fn unused() -> AccessError {
        AccessError::internal("not used by these tests")
    }

    impl EntityAccessService for OwnedCalls {
        async fn generate_entity_access_receipt<T: RequiredPermission>(
            &self,
            _user_id: &MacroUserId<Lowercase<'_>>,
            _user_org_id: Option<i64>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<EntityAccessReceipt<T>, AccessError> {
            Err(unused())
        }

        async fn generate_bot_entity_access_receipt<T: RequiredPermission>(
            &self,
            _bot_id: BotId,
            _scope: BotAccessScope,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<EntityAccessReceipt<T>, AccessError> {
            Err(unused())
        }

        async fn get_access_level(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<Option<AccessLevel>, AccessError> {
            Err(unused())
        }

        async fn check_access(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
            _required_level: AccessLevel,
        ) -> Result<AccessLevel, AccessError> {
            Err(unused())
        }

        async fn check_public_access(
            &self,
            _entity_id: &str,
            _entity_type: EntityType,
            _required_level: AccessLevel,
        ) -> Result<AccessLevel, AccessError> {
            Err(unused())
        }

        async fn get_entity_permission(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            entity_type: EntityType,
            _user_org_id: Option<i64>,
        ) -> Result<EntityPermission, AccessError> {
            assert_eq!(entity_type, EntityType::Call);
            Ok(EntityPermission::AccessLevel {
                access_level: AccessLevel::Owner,
            })
        }

        async fn get_crm_entity_permission_with_team(
            &self,
            _user_id: Option<&MacroUserId<Lowercase<'_>>>,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<(EntityPermission, Uuid, TeamRole), AccessError> {
            Err(unused())
        }

        async fn get_users_by_entity(
            &self,
            _entity_id: &str,
            _entity_type: EntityType,
        ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
            Err(unused())
        }

        async fn get_call_channel(
            &self,
            _call_id: &Uuid,
        ) -> Result<Option<CallChannelInfo>, AccessError> {
            Ok(Some(CallChannelInfo {
                channel_id: None,
                share_permission_id: "share-permission".to_string(),
                imported: false,
            }))
        }

        async fn get_call_channel_by_channel_id(
            &self,
            _channel_id: &Uuid,
        ) -> Result<Option<CallChannelInfo>, AccessError> {
            Err(unused())
        }

        async fn get_user_team(
            &self,
            _user_id: &MacroUserId<Lowercase<'_>>,
        ) -> Result<Option<UserTeamInfo>, AccessError> {
            Err(unused())
        }
    }

    /// A scoped session renames a call but never changes who it's shared
    /// with, through either sharing field.
    #[tokio::test]
    async fn a_scoped_session_edits_a_call_but_not_its_sharing() {
        let call_id = Uuid::now_v7();
        let shares = Arc::new(Mutex::new(Vec::new()));
        let mut service = MockCallService::new();
        let seen = shares.clone();
        service
            .expect_edit_call_record()
            .times(2)
            .returning(move |_, request| {
                seen.lock()
                    .unwrap()
                    .push(request.share_permission.is_some() || request.share_with_team.is_some());
                Box::pin(async { Ok(()) })
            });
        let router = call_router(CallRouterState::new(
            Arc::new(service),
            Arc::new(OwnedCalls),
            MacroAuthorizationState::new(Arc::new(Auth)),
        ));
        let edit = |body: &str| {
            Request::patch(format!("/record/{call_id}"))
                .header("authorization", "Bearer owner")
                .header("content-type", "application/json")
                .body(Body::from(body.to_owned()))
                .unwrap()
        };
        let no_send = Attribution {
            scope: Some(SessionScope::NoSend),
            ..Attribution::default()
        };
        for (body, status) in [
            (r#"{"shareWithTeam":true}"#, StatusCode::FORBIDDEN),
            (
                r#"{"sharePermission":{"teamShareAccessLevel":"view"}}"#,
                StatusCode::FORBIDDEN,
            ),
            (r#"{"customName":"Renamed"}"#, StatusCode::NO_CONTENT),
        ] {
            let response = scope_attribution(no_send, router.clone().oneshot(edit(body)))
                .await
                .unwrap();
            assert_eq!(response.status(), status, "{body}");
        }
        let response = router
            .oneshot(edit(r#"{"shareWithTeam":true}"#))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(*shares.lock().unwrap(), [false, true]);
    }

    /// Deleting a call record can't be undone: an account manager's key is
    /// refused before the service runs, while the owner's session and own
    /// API key delete.
    #[tokio::test]
    async fn delete_call_record_refuses_an_account_managers_key() {
        let call_id = Uuid::now_v7();
        let refused = {
            let mut service = MockCallService::new();
            service.expect_delete_call_record().never();
            call_router(CallRouterState::new(
                Arc::new(service),
                Arc::new(OwnedCalls),
                MacroAuthorizationState::new(Arc::new(Auth)),
            ))
            .oneshot(
                Request::delete(format!("/record/{call_id}"))
                    .header("x-macro-user-api-key", "mak_manager")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap()
        };
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(refused.into_body(), 1 << 16)
            .await
            .unwrap();
        assert!(
            String::from_utf8_lossy(&body)
                .contains(macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL)
        );

        for (header, value) in [
            ("x-macro-user-api-key", "mak_owner".to_owned()),
            ("authorization", "Bearer owner".to_owned()),
        ] {
            let mut service = MockCallService::new();
            service
                .expect_delete_call_record()
                .times(1)
                .returning(|_| Box::pin(async { Ok(()) }));
            let response = call_router(CallRouterState::new(
                Arc::new(service),
                Arc::new(OwnedCalls),
                MacroAuthorizationState::new(Arc::new(Auth)),
            ))
            .oneshot(
                Request::delete(format!("/record/{call_id}"))
                    .header(header, value)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
            assert_eq!(response.status(), StatusCode::NO_CONTENT, "{header}");
        }
    }
}

mod call_record_urls {
    use macro_authorization_core::models::CredentialAttribution;
    use uuid::Uuid;

    fn recorded_call() -> call_core::models::CallRecord {
        call_core::models::CallRecord {
            discussion: call_core::models::CallDiscussion::CallChat {
                call_id: Uuid::nil(),
            },
            call_id: Uuid::nil(),
            channel_id: None,
            room_name: None,
            created_by: "macro|member@example.com".to_string(),
            started_at: chrono::DateTime::UNIX_EPOCH,
            ended_at: None,
            duration_ms: None,
            egress_id: None,
            recording_started_at: None,
            recording_key: Some("recordings/r1.mp4".to_string()),
            preview_key: Some("recordings/r1.jpg".to_string()),
            recording_url: Some("https://bucket.example/r1.mp4?X-Amz-Signature=secret".to_string()),
            recording_preview_url: Some(
                "https://bucket.example/r1.jpg?X-Amz-Signature=secret".to_string(),
            ),
            channel_name: None,
            custom_name: None,
            summary: None,
            team_share_access_level: None,
            share_with_team: false,
            is_active: false,
            status: None,
            user_access_level: None,
            viewer_has_declined: false,
            recording_enabled: true,
            recording_stopped_at: None,
            recording_parts: vec![call_core::models::CallRecordingPart {
                index: 1,
                started_at: chrono::DateTime::UNIX_EPOCH,
                stopped_at: None,
                recording_started_at: None,
                recording_key: Some("recordings/r1-part-1.mp4".to_string()),
                recording_url: Some(
                    "https://bucket.example/r1-part-1.mp4?X-Amz-Signature=secret".to_string(),
                ),
            }],
            participants: Vec::new(),
            guests: Vec::new(),
            transcript: Vec::new(),
            source: None,
            imported: false,
        }
    }

    /// A presigned recording URL is a bearer secret for as long as it lasts:
    /// a program reads the call without it and fetches the bytes through
    /// Macro's recording route instead.
    #[test]
    fn a_program_reads_a_call_record_without_presigned_urls() {
        let mut code_mode = axum::http::HeaderMap::new();
        code_mode.insert(
            macro_authorization_inbound::CODE_EXECUTION_HEADER,
            "1".parse().unwrap(),
        );
        let browser = axum::http::HeaderMap::new();
        for (program, attribution, headers) in [
            ("an agent run", CredentialAttribution::Agent, &browser),
            (
                "an owner-identity routine run",
                CredentialAttribution::Routine,
                &browser,
            ),
            (
                "the code-mode runtime",
                CredentialAttribution::Person,
                &code_mode,
            ),
        ] {
            let record = super::super::without_presigned_urls_for_programs(
                recorded_call(),
                attribution,
                headers,
            );
            assert_eq!(record.recording_url, None, "{program}");
            assert_eq!(record.recording_preview_url, None, "{program}");
            assert_eq!(record.recording_parts[0].recording_url, None, "{program}");
            assert!(
                record.recording_key.is_some(),
                "{program}: the bytes stay reachable"
            );
        }
        let person = super::super::without_presigned_urls_for_programs(
            recorded_call(),
            CredentialAttribution::Person,
            &browser,
        );
        assert!(person.recording_url.is_some(), "a person keeps the URLs");
        assert!(person.recording_parts[0].recording_url.is_some());
    }
}

mod meeting_links {
    use super::authenticated_join_routes::router;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use call_core::ports::MockCallService;
    use tower::ServiceExt;
    use uuid::Uuid;

    async fn mint_link(bearer: &str, code_execution: bool) -> StatusCode {
        let mut service = MockCallService::new();
        service.expect_share_call().never();
        let mut request = Request::post(format!("/record/{}/link", Uuid::nil()))
            .header("authorization", format!("Bearer {bearer}"));
        if code_execution {
            request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
        }
        router(service)
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
            .status()
    }

    /// A new meeting link for a call lets anyone holding it join as a guest,
    /// so a program never mints one; a person shares the call from Macro.
    #[tokio::test]
    async fn a_program_cannot_mint_a_link_for_a_call() {
        for (program, bearer, code_execution) in [
            ("an agent run", "agent-jwt", false),
            ("an owner-identity routine run", "routine", false),
            ("the code-mode runtime", "member", true),
        ] {
            assert_eq!(
                mint_link(bearer, code_execution).await,
                StatusCode::FORBIDDEN,
                "{program}"
            );
        }
    }

    /// A person passes the guard; this test router's access store then
    /// answers, so anything but 403 shows the guard let it through.
    #[tokio::test]
    async fn a_person_passes_the_guard() {
        assert_ne!(mint_link("member", false).await, StatusCode::FORBIDDEN);
    }
}

mod recording_settings {
    use super::authenticated_join_routes::router;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use call_core::models::CallRecordingSettings;
    use call_core::ports::MockCallService;
    use tower::ServiceExt;

    const OFF: CallRecordingSettings = CallRecordingSettings {
        recording_enabled: false,
        require_consent: true,
    };

    fn put(bearer: &str, code_execution: bool) -> Request<Body> {
        let mut request = Request::put("/settings")
            .header("authorization", format!("Bearer {bearer}"))
            .header("content-type", "application/json");
        if code_execution {
            request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
        }
        request
            .body(Body::from(
                r#"{"recordingEnabled":false,"requireConsent":true}"#,
            ))
            .unwrap()
    }

    #[tokio::test]
    async fn a_person_saves_and_reads_their_settings() {
        let mut service = MockCallService::new();
        service
            .expect_set_recording_settings()
            .times(1)
            .returning(|actor, settings| {
                assert_eq!(actor.as_ref(), "macro|member@example.com");
                assert_eq!(settings, OFF);
                Box::pin(async move { Ok(settings) })
            });
        service
            .expect_get_recording_settings()
            .times(1)
            .returning(|_| Box::pin(async { Ok(OFF) }));
        let router = router(service);

        let saved = router.clone().oneshot(put("member", false)).await.unwrap();
        assert_eq!(saved.status(), StatusCode::OK);

        let read = router
            .oneshot(
                Request::get("/settings")
                    .header("authorization", "Bearer member")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(read.status(), StatusCode::OK);
        let body = axum::body::to_bytes(read.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "recordingEnabled": false, "requireConsent": true })
        );
    }

    /// Recording settings decide what is captured of other people, so only
    /// the person changes them.
    #[tokio::test]
    async fn a_program_cannot_change_recording_settings() {
        for (program, bearer, code_execution) in [
            ("an agent run", "agent-jwt", false),
            ("an owner-identity routine run", "routine", false),
            ("the code-mode runtime", "member", true),
        ] {
            let mut service = MockCallService::new();
            service.expect_set_recording_settings().never();
            let response = router(service)
                .oneshot(put(bearer, code_execution))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{program}");
        }
    }
}

mod stop_recording {
    use super::authenticated_join_routes::router;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use call_core::models::{CallError, CallRecordingStopped};
    use call_core::ports::MockCallService;
    use tower::ServiceExt;
    use uuid::Uuid;

    const CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b7aa);

    fn stop(bearer: &str, code_execution: bool) -> Request<Body> {
        let mut request = Request::post(format!("/record/{CALL_ID}/recording/stop"))
            .header("authorization", format!("Bearer {bearer}"));
        if code_execution {
            request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
        }
        request.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn the_owner_stops_the_recording() {
        let stopped_at = chrono::DateTime::parse_from_rfc3339("2026-07-27T18:03:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let mut service = MockCallService::new();
        service
            .expect_stop_call_recording()
            .times(1)
            .returning(move |actor, call_id| {
                assert_eq!(actor.as_ref(), "macro|member@example.com");
                assert_eq!(call_id, CALL_ID);
                Box::pin(async move {
                    Ok(CallRecordingStopped {
                        call_id,
                        stopped_at,
                    })
                })
            });

        let response = router(service)
            .oneshot(stop("member", false))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "callId": CALL_ID, "stoppedAt": "2026-07-27T18:03:00Z" })
        );
    }

    #[tokio::test]
    async fn someone_else_is_refused() {
        let mut service = MockCallService::new();
        service
            .expect_stop_call_recording()
            .times(1)
            .returning(|_, _| {
                Box::pin(async {
                    Err(CallError::Forbidden(
                        "Only the call's owner can stop its recording".to_string(),
                    ))
                })
            });

        let response = router(service)
            .oneshot(stop("member", false))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }

    /// A stop answers once it is stored and announced, while its recorder
    /// and agent still stop: a second change meanwhile is told to wait.
    #[tokio::test]
    async fn a_stop_while_another_change_holds_the_recording_is_a_conflict() {
        let mut service = MockCallService::new();
        service
            .expect_stop_call_recording()
            .times(1)
            .returning(|_, _| {
                Box::pin(async {
                    Err(CallError::Conflict(
                        "The call's recording is being stopped or resumed. Try again in a moment."
                            .to_string(),
                    ))
                })
            });

        let response = router(service)
            .oneshot(stop("member", false))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap()["message"],
            "conflict: The call's recording is being stopped or resumed. Try again in a moment."
        );
    }

    /// Whether a call is captured is its owner's own decision, made in the call.
    #[tokio::test]
    async fn a_program_cannot_stop_a_recording() {
        for (program, bearer, code_execution) in [
            ("an agent run", "agent-jwt", false),
            ("an owner-identity routine run", "routine", false),
            ("the code-mode runtime", "member", true),
        ] {
            let mut service = MockCallService::new();
            service.expect_stop_call_recording().never();
            let response = router(service)
                .oneshot(stop(bearer, code_execution))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{program}");
        }
    }
}

mod resume_recording {
    use super::authenticated_join_routes::router;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use call_core::models::{CallError, CallRecordingResumed};
    use call_core::ports::MockCallService;
    use tower::ServiceExt;
    use uuid::Uuid;

    const CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b7ab);

    fn resume(bearer: &str, code_execution: bool) -> Request<Body> {
        let mut request = Request::post(format!("/record/{CALL_ID}/recording/resume"))
            .header("authorization", format!("Bearer {bearer}"));
        if code_execution {
            request = request.header(macro_authorization_inbound::CODE_EXECUTION_HEADER, "1");
        }
        request.body(Body::empty()).unwrap()
    }

    #[tokio::test]
    async fn the_owner_resumes_the_recording() {
        let resumed_at = chrono::DateTime::parse_from_rfc3339("2026-07-27T18:05:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let mut service = MockCallService::new();
        service
            .expect_resume_call_recording()
            .times(1)
            .returning(move |actor, call_id| {
                assert_eq!(actor.as_ref(), "macro|member@example.com");
                assert_eq!(call_id, CALL_ID);
                Box::pin(async move {
                    Ok(CallRecordingResumed {
                        call_id,
                        resumed_at,
                    })
                })
            });

        let response = router(service)
            .oneshot(resume("member", false))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::OK);
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
            serde_json::json!({ "callId": CALL_ID, "resumedAt": "2026-07-27T18:05:00Z" })
        );
    }

    #[tokio::test]
    async fn a_recording_that_is_not_stopped_is_a_conflict() {
        let mut service = MockCallService::new();
        service
            .expect_resume_call_recording()
            .times(1)
            .returning(|_, _| {
                Box::pin(async {
                    Err(CallError::Conflict(
                        "This call's recording isn't stopped".to_string(),
                    ))
                })
            });

        let response = router(service)
            .oneshot(resume("member", false))
            .await
            .unwrap();

        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    /// Whether a call is captured is its owner's own decision, made in the call.
    #[tokio::test]
    async fn a_program_cannot_resume_a_recording() {
        for (program, bearer, code_execution) in [
            ("an agent run", "agent-jwt", false),
            ("an owner-identity routine run", "routine", false),
            ("the code-mode runtime", "member", true),
        ] {
            let mut service = MockCallService::new();
            service.expect_resume_call_recording().never();
            let response = router(service)
                .oneshot(resume(bearer, code_execution))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::FORBIDDEN, "{program}");
        }
    }
}
