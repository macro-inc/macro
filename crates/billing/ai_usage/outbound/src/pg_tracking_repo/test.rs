use super::*;
use ai_usage_core::SYSTEM_USER_ID;
use ai_usage_core::tracking::UsageTrackingService;
use ai_usage_core::{
    DerivedCacheMiss, PromptCacheDiagnosis, PromptCacheOutcome, ProviderCacheMiss, ServiceTier,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use std::sync::Arc;

fn request() -> TrackedInvocation {
    TrackedInvocation {
        run_id: RunId::new(),
        invocation_id: InvocationId::new(),
        user: SYSTEM_USER_ID.clone(),
        feature: AiFeature::ChatRename,
        entity: None,
        model: ProviderModel::new("anthropic", "unreviewed-model").unwrap(),
        occurred_at: Utc::now(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn observations_are_idempotent_and_never_enter_financial_accounting(pool: PgPool) {
    let service = UsageTrackingService::new(Arc::new(PgTrackingRepo::new(pool.clone())));
    let request = request();
    assert_eq!(
        service.begin(request.clone()).await.unwrap(),
        WriteDisposition::Inserted
    );
    assert_eq!(
        service.begin(request.clone()).await.unwrap(),
        WriteDisposition::Replayed
    );
    let mut changed = request.clone();
    changed.feature = AiFeature::Chat;
    assert!(matches!(
        service.begin(changed).await,
        Err(FinancialError::ReplayConflict { .. })
    ));
    let evidence = FinalizeInvocation {
        invocation_id: request.invocation_id,
        occurred_at: Utc::now(),
        provider_request_id: Some(ProviderRequestId::new("response-1").unwrap()),
        outcome: ProviderOutcome::Failed,
        usage: UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(10, 2, 3, 4, 0)),
    };
    let diagnostics = CallDiagnostics {
        service_tier: Some(ServiceTier::Priority),
        prompt_cache: Some(PromptCacheDiagnosis {
            outcome: PromptCacheOutcome::PartialMiss,
            provider_reason: Some(ProviderCacheMiss::Unknown("region_changed".to_owned())),
            derived_reason: Some(DerivedCacheMiss::SystemChanged),
            changed_section: Some("memory"),
        }),
    };
    let (first, second) = tokio::join!(
        service.finalize(evidence.clone(), diagnostics.clone()),
        service.finalize(evidence.clone(), diagnostics.clone()),
    );
    let dispositions = [first.unwrap(), second.unwrap()];
    assert!(dispositions.contains(&WriteDisposition::Inserted));
    assert!(dispositions.contains(&WriteDisposition::Replayed));
    // A redelivery is matched on its evidence alone and never rewrites the
    // stored diagnostics.
    assert_eq!(
        service
            .finalize(evidence.clone(), CallDiagnostics::default())
            .await
            .unwrap(),
        WriteDisposition::Replayed
    );
    let mut conflict = evidence.clone();
    conflict.outcome = ProviderOutcome::Succeeded;
    assert!(matches!(
        service.finalize(conflict, CallDiagnostics::default()).await,
        Err(FinancialError::ReplayConflict { .. })
    ));
    let row = sqlx::query!(
        r#"SELECT finalization AS "finalization: Json<StateData>", service_tier,
                  prompt_cache_outcome, prompt_cache_provider_reason,
                  prompt_cache_derived_reason, prompt_cache_changed_section
           FROM ai_usage_observation WHERE invocation_id = $1"#,
        request.invocation_id.as_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.service_tier.as_deref(), Some("priority"));
    assert_eq!(row.prompt_cache_outcome.as_deref(), Some("partial_miss"));
    assert_eq!(
        row.prompt_cache_provider_reason.as_deref(),
        Some("region_changed")
    );
    assert_eq!(
        row.prompt_cache_derived_reason.as_deref(),
        Some("system_changed")
    );
    assert_eq!(row.prompt_cache_changed_section.as_deref(), Some("memory"));
    assert_eq!(
        row.finalization.unwrap().0.decode().unwrap(),
        observation_state(evidence)
    );
    let count = sqlx::query_scalar!("SELECT count(*) FROM ai_financial_invocation")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, Some(0));
    let count = sqlx::query_scalar!("SELECT count(*) FROM ai_usage")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, Some(0));
}

#[test]
fn missing_usage_is_not_measured_zero_or_exempt() {
    for (usage, unresolved) in [
        (UsageEvidence::Missing(UnresolvedReason::Interrupted), true),
        (
            UsageEvidence::Missing(UnresolvedReason::UsageNotReported),
            true,
        ),
        (
            UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(0, 0, 0, 0, 0)),
            false,
        ),
    ] {
        let state = observation_state(FinalizeInvocation {
            invocation_id: InvocationId::new(),
            occurred_at: Utc::now(),
            provider_request_id: None,
            outcome: ProviderOutcome::Unknown,
            usage,
        });
        if unresolved {
            assert!(matches!(state, InvocationState::Unresolved { .. }));
        } else {
            assert!(matches!(
                state,
                InvocationState::Unpriced {
                    reason: UnpricedReason::MissingRate,
                    ..
                }
            ));
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn observation_database_failure_preserves_sqlx_source(pool: sqlx::PgPool) {
    pool.close().await;
    let error = PgTrackingRepo::new(pool)
        .begin(request())
        .await
        .unwrap_err();
    let FinancialError::Infrastructure(report) = error else {
        panic!("database failure must retain the existing domain error variant");
    };
    assert!(matches!(
        report.downcast_current_context::<sqlx::Error>(),
        Some(sqlx::Error::PoolClosed)
    ));
}
