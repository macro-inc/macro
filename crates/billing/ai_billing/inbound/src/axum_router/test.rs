use super::{ReturnUrlError, UpdateAutoReloadRequest, get_plans_handler, validate_return_url};
use ai_billing_core::{
    AUTO_RELOAD_DEFAULT_MINIMUM_CENTS, AUTO_RELOAD_DEFAULT_TARGET_CENTS,
    AUTO_RELOAD_TARGET_MAX_CENTS, AiPricing, AutoReloadThresholds, IncludedAllowanceCents,
    OverageMarkupPercent, PlanAllowances, PlanTier,
};
use axum::extract::State;

#[test]
fn return_urls_must_be_https_on_the_calling_origin() {
    let origin = Some("https://macro.com");
    assert_eq!(
        validate_return_url("https://macro.com/app/settings/billing?x=1", origin),
        Ok(())
    );
    // Without an Origin header any https URL without credentials passes.
    assert_eq!(
        validate_return_url("https://preview.macro.com/app", None),
        Ok(())
    );
    assert_eq!(
        validate_return_url("http://localhost:3000/app", Some("http://localhost:3000")),
        Ok(())
    );
    assert_eq!(
        validate_return_url("https://macro.com:443/app", origin),
        Ok(())
    );
    assert_eq!(
        validate_return_url("https://macro.com:8443/app", origin),
        Err(ReturnUrlError::Origin)
    );
    assert_eq!(
        validate_return_url("https://evil.example/app", origin),
        Err(ReturnUrlError::Origin)
    );
    assert_eq!(
        validate_return_url("http://macro.com/app", None),
        Err(ReturnUrlError::Scheme)
    );
    assert_eq!(
        validate_return_url("javascript:alert(1)", None),
        Err(ReturnUrlError::Unparseable)
    );
    assert_eq!(
        validate_return_url("/app/settings/billing", None),
        Err(ReturnUrlError::Unparseable)
    );
    assert_eq!(
        validate_return_url("https://user:pw@macro.com/app", None),
        Err(ReturnUrlError::Credentials)
    );
}

fn catalog_pricing() -> AiPricing {
    let pricing = crate::pricing_fixture::pricing();
    AiPricing::new(
        PlanAllowances {
            business: IncludedAllowanceCents::new(6_000).unwrap(),
            ..pricing.allowances()
        },
        OverageMarkupPercent::new(pricing.overage_markup_percent()).unwrap(),
    )
}

#[tokio::test]
async fn plan_catalog_lists_every_tier_and_marks_the_purchasable_ones() {
    let pricing = catalog_pricing();
    let catalog = get_plans_handler(State(pricing)).await.0;
    let summary = catalog
        .plans
        .iter()
        .map(|plan| (plan.tier, plan.purchasable, plan.included_ai_cents_per_seat))
        .collect::<Vec<_>>();

    // The frontend reads allowances from here, so every tier it can display is
    // listed with its own configured allowance; Free's is its monthly hard cap.
    assert_eq!(
        summary,
        vec![
            (
                PlanTier::Free,
                false,
                pricing.included_allowance_cents_for(PlanTier::Free)
            ),
            (
                PlanTier::Premium,
                true,
                pricing.included_allowance_cents_for(PlanTier::Premium)
            ),
            (
                PlanTier::Business,
                true,
                pricing.included_allowance_cents_for(PlanTier::Business)
            ),
            (
                PlanTier::Max,
                true,
                pricing.included_allowance_cents_for(PlanTier::Max)
            ),
        ]
    );
    assert_eq!(summary[0].2, 500);
    assert_eq!(summary[1].2, 2_000);
    assert_eq!(summary[2].2, 6_000);
    assert_eq!(summary[3].2, 10_000);

    // The Auto-Reload dialog reads its starting values and ceiling from here.
    assert_eq!(
        catalog.auto_reload_target_max_cents,
        AUTO_RELOAD_TARGET_MAX_CENTS
    );
    assert_eq!(
        catalog.auto_reload_defaults.minimum_balance_cents,
        AUTO_RELOAD_DEFAULT_MINIMUM_CENTS
    );
    assert_eq!(
        catalog.auto_reload_defaults.target_balance_cents,
        AUTO_RELOAD_DEFAULT_TARGET_CENTS
    );

    // Paid plans start Auto-Reload with a monthly limit sized to the plan.
    assert_eq!(
        catalog
            .plans
            .iter()
            .map(|plan| plan.auto_reload_default_monthly_limit_cents)
            .collect::<Vec<_>>(),
        vec![None, Some(20_000), Some(40_000), Some(100_000)]
    );
}

#[tokio::test]
async fn plan_catalog_lists_annual_prices_only_for_plans_sold_annually() {
    let catalog = get_plans_handler(State(catalog_pricing())).await.0;
    let prices = catalog
        .plans
        .iter()
        .map(|plan| {
            (
                plan.tier,
                plan.monthly_price_cents,
                plan.annual_price_per_month_cents,
            )
        })
        .collect::<Vec<_>>();

    assert_eq!(
        prices,
        vec![
            (PlanTier::Free, 0, None),
            (PlanTier::Premium, 4_000, None),
            (PlanTier::Business, 9_000, Some(8_000)),
            (PlanTier::Max, 22_000, Some(20_000)),
        ]
    );
}

#[test]
fn auto_reload_request_reads_camel_case_and_defaults_the_monthly_limit() {
    let with_limit: UpdateAutoReloadRequest = serde_json::from_str(
        r#"{"enabled":true,"minimumBalanceCents":500,"targetBalanceCents":2000,"monthlySpendLimitCents":5000}"#,
    )
    .unwrap();
    assert!(with_limit.enabled);
    assert_eq!(
        AutoReloadThresholds::from(&with_limit),
        AutoReloadThresholds {
            minimum_cents: 500,
            target_cents: 2_000,
            monthly_limit_cents: Some(5_000),
        }
    );

    let without_limit: UpdateAutoReloadRequest = serde_json::from_str(
        r#"{"enabled":false,"minimumBalanceCents":500,"targetBalanceCents":2000}"#,
    )
    .unwrap();
    assert!(!without_limit.enabled);
    assert_eq!(without_limit.monthly_spend_limit_cents, None);

    let null_limit: UpdateAutoReloadRequest = serde_json::from_str(
        r#"{"enabled":true,"minimumBalanceCents":500,"targetBalanceCents":2000,"monthlySpendLimitCents":null}"#,
    )
    .unwrap();
    assert_eq!(null_limit.monthly_spend_limit_cents, None);
}

mod account_manager {
    use super::super::{AiBillingRouterState, ai_billing_router};
    use ai_billing_core::{
        AllowanceDecision, AllowancePosition, AutoReloadThresholds, BillingError, BillingService,
        CreditPurchase, Result as BillingResult, UsageSnapshot,
    };
    use axum::{
        Router,
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use chrono::{DateTime, Utc};
    use macro_authorization_core::models::{
        AccountManagerCredential, AuthorizedUserApiKey, InternalIdentityClaims,
        MacroAuthorizationError, ValidatedCredential,
    };
    use macro_authorization_core::ports::MacroAuthorizationService;
    use macro_authorization_inbound::MacroAuthorizationState;
    use macro_user_id::user_id::MacroUserIdStr;
    use model_user::UserContext;
    use rootcause::Report;
    use std::sync::Arc;
    use tower::ServiceExt;

    const PERSON: &str = "macro|person@example.com";
    const MANAGER_KEY: &str = "mak_manager";
    const PERSON_KEY: &str = "mak_person";
    const SESSION: &str = "session";

    fn person() -> UserContext {
        UserContext {
            user_id: PERSON.to_owned(),
            fusion_user_id: "fusion".to_owned(),
            permissions: None,
            organization_id: None,
        }
    }

    /// `session` is the person's session; `mak_person` their own API key;
    /// `mak_manager` an account manager's key for their account.
    #[derive(Clone)]
    struct Authorization;

    impl MacroAuthorizationService for Authorization {
        async fn authorize(
            &self,
            jwt: &str,
        ) -> Result<UserContext, Report<MacroAuthorizationError>> {
            match jwt {
                SESSION => Ok(person()),
                _ => Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            }
        }

        async fn authorize_identity(
            &self,
            jwt: &str,
        ) -> Result<ValidatedCredential, Report<MacroAuthorizationError>> {
            self.authorize(jwt).await.map(ValidatedCredential::session)
        }

        async fn authorize_internal(
            &self,
            _: &str,
            _: InternalIdentityClaims,
        ) -> Result<Option<UserContext>, Report<MacroAuthorizationError>> {
            Err(Report::new(MacroAuthorizationError::InvalidCredentials))
        }

        async fn authorize_user_api_key(
            &self,
            api_key: &str,
        ) -> Result<AuthorizedUserApiKey, Report<MacroAuthorizationError>> {
            let account_manager = match api_key {
                PERSON_KEY => None,
                MANAGER_KEY => Some(AccountManagerCredential {
                    grant_id: Default::default(),
                    manager_user_id: MacroUserIdStr::try_from("macro|agent@example.com").unwrap(),
                    via: macro_authorization_core::models::AccountManagerVia::LegacyKey,
                    scopes: macro_authorization_core::models::ScopeSet::ALL,
                }),
                _ => return Err(Report::new(MacroAuthorizationError::InvalidCredentials)),
            };
            Ok(AuthorizedUserApiKey {
                user_context: person(),
                account_manager,
            })
        }
    }

    /// Every billing call answers `FreePlan` (402), so a request that got past
    /// authorization is told apart from a refused one (403).
    struct FreePlanBilling;

    impl BillingService for FreePlanBilling {
        async fn change_plan(
            &self,
            _: &MacroUserIdStr<'_>,
            _: ai_billing_core::plan_change::PlanChange,
        ) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
        async fn check_allowance(
            &self,
            _: &MacroUserIdStr<'_>,
        ) -> BillingResult<AllowanceDecision> {
            Err(BillingError::FreePlan)
        }
        async fn allowance_position(
            &self,
            _: &MacroUserIdStr<'_>,
        ) -> BillingResult<AllowancePosition> {
            Err(BillingError::FreePlan)
        }
        async fn snapshot(&self, _: &MacroUserIdStr<'_>) -> BillingResult<UsageSnapshot> {
            Err(BillingError::FreePlan)
        }
        async fn settle(&self, _: &MacroUserIdStr<'_>) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
        async fn update_overage(
            &self,
            _: &MacroUserIdStr<'_>,
            _: bool,
            _: i64,
        ) -> BillingResult<UsageSnapshot> {
            Err(BillingError::FreePlan)
        }
        async fn update_auto_reload(
            &self,
            _: &MacroUserIdStr<'_>,
            _: bool,
            _: AutoReloadThresholds,
        ) -> BillingResult<UsageSnapshot> {
            Err(BillingError::FreePlan)
        }
        async fn create_credit_checkout(
            &self,
            _: &MacroUserIdStr<'_>,
            _: i64,
            _: String,
            _: String,
        ) -> BillingResult<String> {
            Err(BillingError::FreePlan)
        }
        async fn purchase_credits(
            &self,
            _: &MacroUserIdStr<'_>,
            _: i64,
        ) -> BillingResult<CreditPurchase> {
            Err(BillingError::FreePlan)
        }
        async fn apply_credit_purchase(
            &self,
            _: &MacroUserIdStr<'_>,
            _: i64,
            _: &str,
        ) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
        async fn sync_period(
            &self,
            _: &MacroUserIdStr<'_>,
            _: DateTime<Utc>,
            _: DateTime<Utc>,
            _: Option<ai_billing_core::period::SubscriptionPeriod>,
        ) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
        async fn mark_overage_invoice(&self, _: &str, _: bool) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
        async fn mark_credit_reload_invoice(
            &self,
            _: &str,
            _: Option<macro_uuid::Uuid>,
            _: bool,
        ) -> BillingResult<()> {
            Err(BillingError::FreePlan)
        }
    }

    fn app() -> Router {
        ai_billing_router(AiBillingRouterState {
            service: Arc::new(FreePlanBilling),
            pricing: super::catalog_pricing(),
            authorization_state: MacroAuthorizationState::new(Arc::new(Authorization)),
        })
    }

    async fn send(
        method: &str,
        path: &str,
        body: &str,
        credential: (&str, String),
    ) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(credential.0, credential.1)
            .header("content-type", "application/json")
            .body(Body::from(body.to_owned()))
            .unwrap();
        let response = app().oneshot(request).await.unwrap();
        let status = response.status();
        let body = to_bytes(response.into_body(), 1 << 16).await.unwrap();
        (status, String::from_utf8(body.to_vec()).unwrap())
    }

    /// Billing routes move money: a manager's key is refused, while the
    /// person's session and their own API key reach the billing service.
    #[tokio::test]
    async fn billing_writes_refuse_an_account_managers_key() {
        let routes = [
            (
                "POST",
                "/ai-billing/credits/purchase",
                r#"{"amountCents":1000}"#,
            ),
            (
                "POST",
                "/ai-billing/credits/checkout",
                r#"{"amountCents":1000,"successUrl":"https://macro.com/a","cancelUrl":"https://macro.com/b"}"#,
            ),
            (
                "PATCH",
                "/ai-billing/auto-reload",
                r#"{"enabled":true,"minimumBalanceCents":500,"targetBalanceCents":2000}"#,
            ),
            (
                "PATCH",
                "/ai-billing/overage",
                r#"{"enabled":false,"limitCents":0}"#,
            ),
        ];
        for (method, path, body) in routes {
            let (status, text) = send(
                method,
                path,
                body,
                ("x-macro-user-api-key", MANAGER_KEY.to_owned()),
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            assert!(
                text.contains(macro_authorization_inbound::ACCOUNT_MANAGER_NEVER_REFUSAL),
                "{method} {path}: {text}"
            );

            let (status, _) = send(
                method,
                path,
                body,
                ("x-macro-user-api-key", PERSON_KEY.to_owned()),
            )
            .await;
            assert_eq!(
                status,
                StatusCode::PAYMENT_REQUIRED,
                "{method} {path} own key"
            );

            let (status, _) = send(
                method,
                path,
                body,
                ("authorization", format!("Bearer {SESSION}")),
            )
            .await;
            assert_eq!(
                status,
                StatusCode::PAYMENT_REQUIRED,
                "{method} {path} session"
            );
        }
    }
}
