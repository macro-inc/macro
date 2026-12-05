//! The existing plan-upgrade regression against real billing/usage persistence.
use crate::service_fakes::{FakeEntitlements, FakePayments, user};
use ai_billing_core::{models::*, ports::*, service::BillingServiceImpl};
use ai_usage_core::AiUsageEnforcement;
use chrono::{DateTime, Utc};

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn all_plan_upgrades_reset_the_real_snapshot_and_gate(pool: sqlx::PgPool) {
    for (from, to) in [
        (PlanTier::Free, PlanTier::Premium),
        (PlanTier::Free, PlanTier::Max),
        (PlanTier::Premium, PlanTier::Max),
    ] {
        assert_upgrade_resets_snapshot_and_gate(pool.clone(), from, to).await;
    }
}

async fn assert_upgrade_resets_snapshot_and_gate(pool: sqlx::PgPool, from: PlanTier, to: PlanTier) {
    use crate::{PgBillingRepo, PgUsageReader};
    use ai_billing_core::plan_change::PlanChange;
    use ai_usage_outbound::PgUsageRepo;
    use {
        ai_usage_core::AiFeature, ai_usage_core::CompletionUsage, ai_usage_core::ModelPricing,
        ai_usage_core::Price, ai_usage_core::Usage, ai_usage_core::UsageAmount,
        ai_usage_core::UsageRepo,
    };
    let payer = user(&format!("upgrade-{from:?}-{to:?}@x.com"));
    let ents = FakeEntitlements::default().with(Entitlement::personal(payer.clone(), from));
    let pricing = crate::pricing_fixture::pricing();
    let svc = BillingServiceImpl::new(
        ents.clone(),
        PgUsageReader::new(pool.clone()),
        PgBillingRepo::new(pool.clone(), pricing),
        FakePayments::default(),
        pricing,
    )
    .with_enforcement(AiUsageEnforcement::Enabled);
    // PostgreSQL stores timestamps at microsecond precision.
    let now = DateTime::from_timestamp_micros(Utc::now().timestamp_micros()).unwrap();
    let period = BillingPeriod {
        start: now - chrono::Duration::days(1),
        end: now + chrono::Duration::days(29),
    };
    svc.sync_period(&payer, period.start, period.end, None)
        .await
        .unwrap();
    let usage_repo = PgUsageRepo::new(pool.clone());
    let mut usage = CompletionUsage {
        feature: AiFeature::Chat,
        user: payer.clone(),
        entity: None,
        agent_api_key_id: None,
        agent_session_id: None,
        agent_user_id: None,
        routine: None,
        cost: Usage {
            amount: UsageAmount::Tokens {
                input: 1_000_000,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            },
            model: "upgrade-test".into(),
            price: Some(Price {
                pricing: ModelPricing::Tokens {
                    input: 20.0,
                    output: 0.0,
                    cache_read: None,
                    cache_write: None,
                },
                total: 20.0,
            }),
            created_at: now - chrono::Duration::seconds(1),
        },
    };
    usage_repo.insert_usage(&usage, true).await.unwrap();
    // Usage writes use the database clock, so place this fixture explicitly.
    sqlx::query!("UPDATE ai_usage SET created_at = $2 WHERE id = (SELECT id FROM ai_usage WHERE user_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1)", payer.as_ref(), usage.cost.created_at)
        .execute(&pool).await.unwrap();
    assert_eq!(svc.snapshot(&payer).await.unwrap().used_cents, 2_000);
    assert!(matches!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Deny(_)
    ));
    ents.set(Entitlement::personal(payer.clone(), to));
    let change = PlanChange {
        from,
        to,
        at: now,
        period,
    };
    BillingService::change_plan(&svc, &payer, change)
        .await
        .unwrap();
    let snapshot = svc.snapshot(&payer).await.unwrap();
    assert_eq!(snapshot.used_cents, 0);
    assert_eq!(
        snapshot.included_cents,
        to.included_ai_cents_per_seat(pricing)
    );
    assert_eq!(
        (snapshot.period_start, snapshot.period_end),
        (period.start, period.end)
    );
    assert!(matches!(
        svc.check_allowance(&payer).await.unwrap(),
        AllowanceDecision::Allow
    ));
    usage.cost.created_at = now;
    usage.cost.price.as_mut().unwrap().total = 2.0;
    usage_repo.insert_usage(&usage, true).await.unwrap();
    // Usage writes use the database clock, so place this fixture explicitly.
    sqlx::query!("UPDATE ai_usage SET created_at = $2 WHERE id = (SELECT id FROM ai_usage WHERE user_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1)", payer.as_ref(), usage.cost.created_at)
        .execute(&pool).await.unwrap();
    BillingService::change_plan(&svc, &payer, change)
        .await
        .unwrap();
    assert_eq!(svc.snapshot(&payer).await.unwrap().used_cents, 200);
}
