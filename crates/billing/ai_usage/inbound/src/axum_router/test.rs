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
    assert_eq!(decode_ledger_cursor(&encoded), Ok(cursor));

    for bad in [
        "",
        "!!!not-base64!!!",
        &URL_SAFE_NO_PAD.encode("missing-separator"),
        &URL_SAFE_NO_PAD.encode("not-a-timestamp|00000000-0000-0000-0000-000000000001"),
        &URL_SAFE_NO_PAD.encode("2026-12-01T10:15:30Z|not-a-uuid"),
        &URL_SAFE_NO_PAD.encode("2026-12-01T10:15:30Z|00000000-0000-0000-0000-000000000001|extra"),
    ] {
        assert_eq!(decode_ledger_cursor(bad), Err("invalid ledger cursor"));
    }
}

#[derive(Clone)]
struct FakeValidator;

impl macro_authorization_core::ports::JwtValidator for FakeValidator {
    fn validate_credential(
        &self,
        jwt: &str,
    ) -> Result<
        macro_authorization_core::models::ValidatedCredential,
        rootcause::Report<macro_authorization_core::models::MacroAuthorizationError>,
    > {
        Ok(macro_authorization_core::models::ValidatedCredential {
            origin: macro_authorization_core::models::CredentialOrigin::Session,
            identity: macro_authorization_core::models::ValidatedIdentity {
                agent_id: None,
                agent_via: None,
                routine_id: None,
                artifact_id: None,
                user_id: jwt.to_owned(),
                fusion_user_id: "fusion-user".to_owned(),
                organization_id: None,
                permissions: None,
            },
        })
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
    let authorization_state = MacroAuthorizationState::new(Arc::new(
        macro_authorization_core::service::MacroAuthorizationServiceImpl::new(
            FakeValidator,
            macro_authorization_core::models::InternalAuthConfig {
                api_key: "test-internal-key".to_owned(),
                default_user_id: None,
            },
            macro_authorization_core::ports::NoBotAuthorizer,
            macro_authorization_core::ports::NoUserApiKeyAuthorizer,
        ),
    ));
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
            routine: Some(ai_usage_core::RoutineUsage {
                routine_id,
                root_id: routine_root_id,
                run_id: Some(routine_run_id),
                step: Some(3),
            }),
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
async fn list_usage_ledger_returns_400_on_bad_cursor_or_service_validation_error() {
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    let service = Arc::new(RecordingUsageService::default());
    let app = test_router(service.clone());

    let bad_cursor_resp = app
        .clone()
        .oneshot(
            Request::get("/ai-usage/ledger?cursor=!!!not-base64!!!")
                .header("authorization", "Bearer macro|alice@example.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(bad_cursor_resp.status(), StatusCode::BAD_REQUEST);
    assert!(service.seen.lock().unwrap().is_empty());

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
}
