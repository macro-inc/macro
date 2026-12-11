use super::*;
use serde_json::{Value, json};

fn pricing(body: Value) -> Result<ModelPricing, &'static str> {
    serde_json::from_value::<SetPricingRequest>(body)
        .unwrap()
        .pricing()
}

#[test]
fn omitted_token_prices_cannot_silently_reprice_usage_to_zero() {
    for body in [
        json!({"model": "text-model"}),
        json!({"model": "text-model", "price_per_audio_minute": null}),
        json!({"model": "text-model", "price_per_mil_in": 1.0}),
        json!({"model": "text-model", "price_per_mil_out": 2.0}),
    ] {
        assert_eq!(
            pricing(body),
            Err("provide both token prices, an audio price, or a credit price")
        );
    }
}

#[test]
fn token_prices_remain_explicit_including_free_models() {
    for (input, output) in [(1.0, 2.0), (0.0, 0.0)] {
        assert_eq!(
            pricing(json!({
                "model": "text-model",
                "price_per_mil_in": input,
                "price_per_mil_out": output,
            })),
            Ok(ModelPricing::Tokens {
                input,
                output,
                cache_read: None,
                cache_write: None
            })
        );
    }
}

#[test]
fn audio_prices_allow_omitted_or_zero_token_fields() {
    for body in [
        json!({"model": "whisper-1", "price_per_audio_minute": 0.006}),
        json!({
            "model": "whisper-1",
            "price_per_mil_in": 0.0,
            "price_per_mil_out": 0.0,
            "price_per_audio_minute": 0.006,
        }),
    ] {
        assert_eq!(pricing(body), Ok(ModelPricing::Audio { per_minute: 0.006 }));
    }
}

#[test]
fn mixed_billing_units_are_rejected() {
    for (input, output) in [(1.0, 0.0), (0.0, 2.0)] {
        assert_eq!(
            pricing(json!({
                "model": "whisper-1",
                "price_per_mil_in": input,
                "price_per_mil_out": output,
                "price_per_audio_minute": 0.006,
            })),
            Err("choose token, audio, or credit pricing")
        );
    }
}

#[test]
fn cache_rates_are_optional_and_kept_when_given() {
    assert_eq!(
        pricing(json!({
            "model": "claude-opus-5",
            "price_per_mil_in": 5.0,
            "price_per_mil_out": 25.0,
            "price_per_mil_cache_read": 0.5,
            "price_per_mil_cache_write": 6.25,
        })),
        Ok(ModelPricing::Tokens {
            input: 5.0,
            output: 25.0,
            cache_read: Some(0.5),
            cache_write: Some(6.25),
        })
    );
    assert_eq!(
        pricing(json!({
            "model": "gpt-5.5",
            "price_per_mil_in": 5.0,
            "price_per_mil_out": 30.0,
            "price_per_mil_cache_read": 0.5,
        })),
        Ok(ModelPricing::Tokens {
            input: 5.0,
            output: 30.0,
            cache_read: Some(0.5),
            cache_write: None,
        })
    );
}

#[test]
fn cache_rates_cannot_accompany_audio_pricing() {
    assert_eq!(
        pricing(json!({
            "model": "whisper-1",
            "price_per_audio_minute": 0.006,
            "price_per_mil_cache_read": 0.5,
        })),
        Err("choose token, audio, or credit pricing")
    );
}

#[test]
fn credit_prices_allow_omitted_or_zero_token_fields() {
    for body in [
        json!({"model": "tavily", "price_per_provider_credit": 0.008}),
        json!({
            "model": "tavily",
            "price_per_mil_in": 0.0,
            "price_per_mil_out": 0.0,
            "price_per_provider_credit": 0.008,
        }),
    ] {
        assert_eq!(
            pricing(body),
            Ok(ModelPricing::ProviderCredits { per_credit: 0.008 })
        );
    }
}

#[test]
fn credit_prices_cannot_accompany_token_or_audio_pricing() {
    for body in [
        json!({
            "model": "tavily",
            "price_per_mil_in": 1.0,
            "price_per_mil_out": 2.0,
            "price_per_provider_credit": 0.008,
        }),
        json!({
            "model": "tavily",
            "price_per_mil_cache_read": 0.5,
            "price_per_provider_credit": 0.008,
        }),
        json!({
            "model": "tavily",
            "price_per_audio_minute": 0.006,
            "price_per_provider_credit": 0.008,
        }),
    ] {
        assert_eq!(pricing(body), Err("choose token, audio, or credit pricing"));
    }
}

#[test]
fn ledger_cursor_roundtrips_and_rejects_malformed_values() {
    let cursor = UsageLedgerCursor {
        created_at: "2026-12-01T10:15:30.123456Z".parse().unwrap(),
        id: Uuid::from_u128(0x0193_0000_0000_7000_8000_0000_0000_0001),
    };
    let encoded = encode_ledger_cursor(cursor);
    assert_eq!(
        URL_SAFE_NO_PAD.decode(&encoded).unwrap(),
        format!("2026-12-01T10:15:30.123456Z|{}", cursor.id).into_bytes()
    );
    assert_eq!(decode_ledger_cursor(&encoded), Ok(cursor));

    for bad in [
        "",
        "!!!not-base64!!!",
        &URL_SAFE_NO_PAD.encode("missing-separator"),
        &URL_SAFE_NO_PAD.encode("not-a-timestamp|00000000-0000-0000-0000-000000000001"),
        &URL_SAFE_NO_PAD.encode("2026-12-01T10:15:30Z|not-a-uuid"),
        &URL_SAFE_NO_PAD.encode("2026-12-01T10:15:30Z|00000000-0000-0000-0000-000000000001|extra"),
        // Sub-microsecond precision (7..=9 digits and >9 digits that Chrono would otherwise truncate)
        &URL_SAFE_NO_PAD
            .encode("2026-12-01T10:15:30.1234567Z|00000000-0000-0000-0000-000000000001"),
        &URL_SAFE_NO_PAD
            .encode("2026-12-01T10:15:30.123456789Z|00000000-0000-0000-0000-000000000001"),
        &URL_SAFE_NO_PAD
            .encode("2026-06-15T12:00:00.1234560001Z|00000000-0000-0000-0000-000000000001"),
        // Leap second
        &URL_SAFE_NO_PAD.encode("2026-12-31T23:59:60Z|00000000-0000-0000-0000-000000000001"),
        // Out of supported UTC range (pre-1970 and post-9999 via offset)
        &URL_SAFE_NO_PAD.encode("1969-12-31T23:59:59.999999Z|00000000-0000-0000-0000-000000000001"),
        &URL_SAFE_NO_PAD.encode("9999-12-31T23:59:59-01:00|00000000-0000-0000-0000-000000000001"),
    ] {
        assert_eq!(
            decode_ledger_cursor(bad),
            Err("invalid ledger cursor"),
            "expected error for cursor {bad}"
        );
    }

    // Trailing zeros beyond 6 fractional digits represent the exact same microsecond and succeed.
    let zero_padded = URL_SAFE_NO_PAD
        .encode("2026-06-15T12:00:00.1234560000Z|00000000-0000-0000-0000-000000000001");
    assert_eq!(
        decode_ledger_cursor(&zero_padded),
        Ok(UsageLedgerCursor {
            created_at: "2026-06-15T12:00:00.123456Z".parse().unwrap(),
            id: Uuid::from_u128(1),
        })
    );
}

fn test_user_context(user_id: &str) -> model_user::UserContext {
    model_user::UserContext {
        user_id: user_id.to_owned(),
        fusion_user_id: "fusion-user".to_owned(),
        organization_id: None,
        permissions: None,
    }
}

fn test_user_auth(
    user_id: &str,
    origin: macro_authorization_core::models::CredentialOrigin,
) -> macro_authorization_core::models::MacroUserAuthentication {
    macro_authorization_core::models::MacroUserAuthentication {
        origin,
        agent_id: None,
        agent_via: None,
        routine_id: None,
        artifact_id: None,
        macro_user_id: MacroUserIdStr::try_from(user_id.to_owned()).unwrap(),
        user_context: test_user_context(user_id),
    }
}

#[derive(Clone)]
struct FakeAuthService;

impl MacroAuthorizationService for FakeAuthService {
    async fn authorize(
        &self,
        jwt: &str,
    ) -> Result<
        model_user::UserContext,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        let user_id = jwt.strip_prefix("scoped:").unwrap_or(jwt);
        Ok(test_user_context(user_id))
    }

    async fn authorize_identity(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        let (origin, user_id) = if let Some(user_id) = jwt.strip_prefix("scoped:") {
            (
                macro_authorization_core::models::CredentialOrigin::ScopedMacroApiJwt,
                user_id,
            )
        } else {
            (
                macro_authorization_core::models::CredentialOrigin::Session,
                jwt,
            )
        };
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: user_id.to_owned(),
                fusion_user_id: "fusion-user".to_owned(),
                organization_id: None,
                permissions: None,
            },
        })
    }

    async fn authorize_user_api_key(
        &self,
        api_key: &str,
    ) -> Result<
        macro_authorization_core::models::AuthorizedUserApiKey,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if let Some(user_id) = api_key.strip_prefix("manager:") {
            Ok(macro_authorization_core::models::AuthorizedUserApiKey {
                user_context: test_user_context(user_id),
                account_manager: Some(macro_authorization_core::models::AccountManagerCredential {
                    grant_id: Uuid::from_u128(900),
                    manager_user_id: MacroUserIdStr::try_from(
                        "macro|manager@example.com".to_owned(),
                    )
                    .unwrap(),
                    via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
            })
        } else if let Some(user_id) = api_key.strip_prefix("key:") {
            Ok(macro_authorization_core::models::AuthorizedUserApiKey {
                user_context: test_user_context(user_id),
                account_manager: None,
            })
        } else {
            Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ))
        }
    }

    async fn authorize_bot(
        &self,
        bot_token: &str,
        bot_scope: macro_authorization_core::models::BotScope,
        acting_user: Option<macro_authorization_core::models::BotActingUserClaims>,
    ) -> Result<
        macro_authorization_core::models::BotAuthentication,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if bot_token != "bot-acting" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        let acting_id = acting_user
            .and_then(|claims| claims.user_id)
            .unwrap_or_else(|| "macro|alice@example.com".to_owned());
        Ok(macro_authorization_core::models::BotAuthentication {
            bot_id: bot_id::BotId::new_from_uuid(Uuid::from_u128(1)),
            token_id: Uuid::from_u128(2),
            bot_scope,
            team_id: Some(Uuid::from_u128(3)),
            acting_user: Some(test_user_auth(
                &acting_id,
                macro_authorization_core::models::CredentialOrigin::Bot,
            )),
        })
    }

    async fn authorize_harness(
        &self,
        harness_token: &str,
        acting_user_claim: Option<String>,
    ) -> Result<
        macro_authorization_core::models::HarnessAuthentication,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if harness_token != "harness-acting" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        let acting_id = acting_user_claim.unwrap_or_else(|| "macro|alice@example.com".to_owned());
        Ok(macro_authorization_core::models::HarnessAuthentication {
            harness_id: harness_id::HarnessId::new_from_uuid(Uuid::from_u128(4)),
            token_id: Uuid::from_u128(5),
            owner: macro_authorization_core::models::HarnessAuthorizationOwner::User {
                user_id: "macro|owner@example.com".to_owned(),
            },
            acting_user: test_user_auth(
                &acting_id,
                macro_authorization_core::models::CredentialOrigin::Harness,
            ),
        })
    }

    async fn authorize_internal(
        &self,
        provided_key: &str,
        claims: macro_authorization_core::models::InternalIdentityClaims,
    ) -> Result<
        Option<model_user::UserContext>,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        if provided_key != "test-internal-key" {
            return Err(rootcause::Report::new(
                macro_authorization_core::models::MacroAuthorizationError::InvalidCredentials,
            ));
        }
        Ok(claims.user_id.map(|user_id| test_user_context(&user_id)))
    }
}

#[derive(Default)]
struct RecordingUsageService {
    seen: std::sync::Mutex<Vec<(MacroUserIdStr<'static>, UsageLedgerParams)>>,
    page: std::sync::Mutex<Option<ai_usage_core::UsageLedgerPage>>,
    error: std::sync::Mutex<Option<&'static str>>,
}

impl UsageService for RecordingUsageService {
    async fn get_usage(
        &self,
        _actor: MacroUserIdStr<'static>,
        _params: UsageApiParams,
    ) -> ai_usage_core::Result<ai_usage_core::UsageSummary> {
        unreachable!()
    }

    async fn set_pricing(
        &self,
        _actor: MacroUserIdStr<'static>,
        _model: String,
        _pricing: ModelPricing,
    ) -> ai_usage_core::Result<()> {
        unreachable!()
    }

    async fn list_user_ledger(
        &self,
        actor: MacroUserIdStr<'static>,
        params: UsageLedgerParams,
    ) -> ai_usage_core::Result<ai_usage_core::UsageLedgerPage> {
        self.seen.lock().unwrap().push((actor, params));
        if let Some(msg) = *self.error.lock().unwrap() {
            return Err(UsageError::InvalidLedgerQuery(msg));
        }
        Ok(self
            .page
            .lock()
            .unwrap()
            .take()
            .unwrap_or(ai_usage_core::UsageLedgerPage {
                entries: vec![],
                next_cursor: None,
            }))
    }
}

fn test_router(service: Arc<RecordingUsageService>) -> Router {
    let authorization_state = MacroAuthorizationState::new(Arc::new(FakeAuthService));
    ai_usage_router(AiUsageRouterState {
        service,
        authorization_state,
    })
}

#[tokio::test]
async fn list_usage_ledger_forwards_acting_user_and_serializes_response() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let entry_id = Uuid::from_u128(10);
    let doc_id = Uuid::from_u128(20);
    let session_id = Uuid::from_u128(30);
    let routine_id = Uuid::from_u128(40);
    let routine_root_id = Uuid::from_u128(41);
    let routine_run_id = Uuid::from_u128(42);
    let created_at: DateTime<Utc> = "2026-12-01T12:00:00Z".parse().unwrap();
    let agent = MacroUserIdStr::try_from("macro|agent@example.com".to_owned()).unwrap();

    let next_cursor = UsageLedgerCursor {
        created_at,
        id: entry_id,
    };
    let service = Arc::new(RecordingUsageService::default());
    *service.page.lock().unwrap() = Some(ai_usage_core::UsageLedgerPage {
        entries: vec![ai_usage_core::UsageLedgerEntry {
            id: entry_id,
            feature: AiFeature::AiEditing,
            entity: Some(doc_id),
            agent_session_id: Some(session_id),
            agent_user_id: Some(agent.clone()),
            routine_id: Some(routine_id),
            routine_root_id: Some(routine_root_id),
            routine_run_id: Some(routine_run_id),
            routine_step: Some(3),
            count_usage: true,
            paid_by_agent_api_key: false,
            cost: ai_usage_core::Usage {
                amount: ai_usage_core::UsageAmount::Tokens {
                    input: 1000,
                    output: 500,
                    cache_read: 200,
                    cache_write: 100,
                },
                model: "claude-opus-5".to_string(),
                price: Some(ai_usage_core::Price {
                    pricing: ModelPricing::Tokens {
                        input: 5.0,
                        output: 25.0,
                        cache_read: Some(0.5),
                        cache_write: Some(6.25),
                    },
                    total: 0.018225,
                }),
                created_at,
            },
        }],
        next_cursor: Some(next_cursor),
    });

    let app = test_router(service.clone());
    let req = Request::get(format!(
        "/ai-usage/ledger?agent_session_id={session_id}&counted_only=true&limit=25"
    ))
    .header("authorization", "Bearer macro|alice@example.com")
    .body(Body::empty())
    .unwrap();

    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(json["next_cursor"], encode_ledger_cursor(next_cursor));
    assert_eq!(json["entries"].as_array().unwrap().len(), 1);
    let row = &json["entries"][0];
    assert_eq!(row["id"], entry_id.to_string());
    assert_eq!(row["feature"], "ai_editing");
    assert_eq!(row["entity_id"], doc_id.to_string());
    assert_eq!(row["entity_type"], "document");
    assert_eq!(row["agent_session_id"], session_id.to_string());
    assert_eq!(row["agent_user_id"], agent.as_ref());
    assert_eq!(row["routine_id"], routine_id.to_string());
    assert_eq!(row["routine_root_id"], routine_root_id.to_string());
    assert_eq!(row["routine_run_id"], routine_run_id.to_string());
    assert_eq!(row["routine_step"], 3);
    assert_eq!(row["count_usage"], true);
    assert_eq!(row["paid_by_agent_api_key"], false);

    let seen = service.seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].0.as_ref(), "macro|alice@example.com");
    assert_eq!(seen[0].1.agent_session_id, Some(session_id));
    assert!(seen[0].1.counted_only);
    assert_eq!(seen[0].1.limit, 25);
}

#[tokio::test]
async fn list_usage_ledger_enforces_user_or_internal_authorization_policy() {
    use axum::{body::Body, http::Request};
    use macro_authorization_inbound::{
        BOT_FOR_MACRO_USER_ID_HEADER, BOT_SCOPE_HEADER, BOT_TOKEN_HEADER,
        HARNESS_FOR_MACRO_USER_ID_HEADER, HARNESS_TOKEN_HEADER, INTERNAL_API_KEY_HEADER,
        INTERNAL_MACRO_USER_ID_HEADER, USER_API_KEY_HEADER,
    };
    use tower::ServiceExt;

    let service = Arc::new(RecordingUsageService::default());
    let app = test_router(service.clone());

    // Allowed credential origins (200 OK).
    let allowed: [(&str, Request<Body>); 4] = [
        (
            "direct session",
            Request::get("/ai-usage/ledger")
                .header("authorization", "Bearer macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "code-mode scoped jwt",
            Request::get("/ai-usage/ledger")
                .header("authorization", "Bearer scoped:macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "user api key",
            Request::get("/ai-usage/ledger")
                .header(USER_API_KEY_HEADER, "key:macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "internal with acting user",
            Request::get("/ai-usage/ledger")
                .header(INTERNAL_API_KEY_HEADER, "test-internal-key")
                .header(INTERNAL_MACRO_USER_ID_HEADER, "macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
    ];

    for (label, req) in allowed {
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK, "{label} should be allowed");
    }
    assert_eq!(service.seen.lock().unwrap().len(), 4);
    service.seen.lock().unwrap().clear();

    // Denied credential origins (401 / 403 JSON ErrorResponse).
    let denied: [(&str, StatusCode, Request<Body>); 5] = [
        (
            // Usage isn't among the areas a manager's grant can reach.
            "account manager api key",
            StatusCode::FORBIDDEN,
            Request::get("/ai-usage/ledger")
                .header(USER_API_KEY_HEADER, "manager:macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "unauthenticated",
            StatusCode::UNAUTHORIZED,
            Request::get("/ai-usage/ledger")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "internal without acting user",
            StatusCode::UNAUTHORIZED,
            Request::get("/ai-usage/ledger")
                .header(INTERNAL_API_KEY_HEADER, "test-internal-key")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "bot acting for user",
            StatusCode::FORBIDDEN,
            Request::get("/ai-usage/ledger")
                .header(BOT_TOKEN_HEADER, "bot-acting")
                .header(BOT_SCOPE_HEADER, "team")
                .header(BOT_FOR_MACRO_USER_ID_HEADER, "macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "harness acting for user",
            StatusCode::FORBIDDEN,
            Request::get("/ai-usage/ledger")
                .header(HARNESS_TOKEN_HEADER, "harness-acting")
                .header(HARNESS_FOR_MACRO_USER_ID_HEADER, "macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
    ];

    for (label, expected_status, req) in denied {
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), expected_status, "{label}");
        let content_type = resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            content_type.starts_with("application/json"),
            "{label} should return JSON, got {content_type}"
        );
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(
            json["message"].is_string(),
            "{label} should return ErrorResponse JSON with message field: {json}"
        );
    }
    assert!(
        service.seen.lock().unwrap().is_empty(),
        "denied callers must never reach the usage service"
    );
}

#[tokio::test]
async fn list_usage_ledger_returns_json_error_response_on_query_cursor_and_auth_400() {
    use axum::{body::Body, http::Request};
    use macro_authorization_inbound::{BOT_TOKEN_HEADER, USER_API_KEY_HEADER};
    use tower::ServiceExt;

    let service = Arc::new(RecordingUsageService::default());
    let app = test_router(service.clone());

    let bad_submicro_cursor = URL_SAFE_NO_PAD
        .encode("2026-06-15T12:00:00.1234560001Z|00000000-0000-0000-0000-000000000001");
    let bad_uri_with_cursor = format!("/ai-usage/ledger?cursor={bad_submicro_cursor}");

    for bad_uri in [
        "/ai-usage/ledger?limit=abc",
        "/ai-usage/ledger?limit=-1",
        "/ai-usage/ledger?from=not-a-date",
        "/ai-usage/ledger?from=2026-06-15T12:00:00.1234567Z",
        "/ai-usage/ledger?from=2026-06-15T12:00:00.1234560001Z",
        "/ai-usage/ledger?until=2026-06-15T12:00:00.1234560001Z",
        "/ai-usage/ledger?from=2026-12-31T23:59:60Z",
        "/ai-usage/ledger?agent_session_id=bad",
        "/ai-usage/ledger?counted_only=maybe",
        "/ai-usage/ledger?cursor=!!!not-base64!!!",
        bad_uri_with_cursor.as_str(),
    ] {
        let resp = app
            .clone()
            .oneshot(
                Request::get(bad_uri)
                    .header("authorization", "Bearer macro|alice@example.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{bad_uri}");
        let content_type = resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            content_type.starts_with("application/json"),
            "{bad_uri} must return JSON ErrorResponse, got {content_type}"
        );
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(
            json["message"].as_str().is_some_and(|s| !s.is_empty()),
            "{bad_uri} must return non-empty message field: {json}"
        );
    }

    // Credential-level 400 (conflicting credentials or malformed delegation headers)
    // must match the exact same JSON ErrorResponse { message } contract.
    for (label, req) in [
        (
            "conflicting bearer + user api key",
            Request::get("/ai-usage/ledger")
                .header("authorization", "Bearer macro|alice@example.com")
                .header(USER_API_KEY_HEADER, "key:macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        ),
        (
            "bot token missing required scope header",
            Request::get("/ai-usage/ledger")
                .header(BOT_TOKEN_HEADER, "bot-acting")
                .body(Body::empty())
                .unwrap(),
        ),
    ] {
        let resp = app.clone().oneshot(req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::BAD_REQUEST, "{label}");
        let content_type = resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        assert!(
            content_type.starts_with("application/json"),
            "{label} must return JSON ErrorResponse, got {content_type}"
        );
        let body = axum::body::to_bytes(resp.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert!(
            json["message"].as_str().is_some_and(|s| !s.is_empty()),
            "{label} must return non-empty message field: {json}"
        );
    }
    assert!(service.seen.lock().unwrap().is_empty());

    // Trailing zeros beyond 6 fractional digits are exact microseconds and succeed
    // for from, until, and cursor.
    let zero_padded_cursor = URL_SAFE_NO_PAD
        .encode("2026-06-15T12:00:00.1234560000Z|00000000-0000-0000-0000-000000000001");
    let ok_resp = app
        .clone()
        .oneshot(
            Request::get(format!(
                "/ai-usage/ledger?from=2026-06-15T12:00:00.1234560000Z&until=2026-06-16T12:00:00.1234560000Z&cursor={zero_padded_cursor}"
            ))
            .header("authorization", "Bearer macro|alice@example.com")
            .body(Body::empty())
            .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ok_resp.status(), StatusCode::OK);
    assert_eq!(service.seen.lock().unwrap().len(), 1);

    // An empty cursor query parameter (?cursor=) behaves as omitted and returns the first page.
    service.seen.lock().unwrap().clear();
    let empty_cursor_resp = app
        .clone()
        .oneshot(
            Request::get("/ai-usage/ledger?cursor=")
                .header("authorization", "Bearer macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(empty_cursor_resp.status(), StatusCode::OK);
    {
        let seen = service.seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].1.cursor, None);
    }

    // Service validation error also returns JSON ErrorResponse { message }.
    *service.error.lock().unwrap() = Some("limit must be between 1 and 500");
    let bad_limit_resp = app
        .oneshot(
            Request::get("/ai-usage/ledger?limit=0")
                .header("authorization", "Bearer macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_limit_resp.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(bad_limit_resp.into_body(), 1024 * 1024)
        .await
        .unwrap();
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["message"], "limit must be between 1 and 500");
}
