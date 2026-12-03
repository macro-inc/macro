use super::*;
use ai_billing_core::{AiAdmissionError, BillingTeam, TeamSeat};
use ai_usage_core::AiFeature;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use std::convert::Infallible;

/// A user in no team; billing then falls back to their roles.
#[derive(Clone)]
struct NoTeams;

impl TeamSeats for NoTeams {
    type Err = Infallible;

    async fn user_teams(&self, _user: &MacroUserIdStr<'_>) -> Result<Vec<BillingTeam>, Infallible> {
        Ok(Vec::new())
    }

    async fn team_payment_status(&self, _team_id: &Uuid) -> Result<bool, Infallible> {
        Ok(false)
    }

    async fn user_billed_plan(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<Option<ai_billing_core::UserPlan>, Self::Err> {
        Ok(None)
    }

    async fn team_subscription_id(&self, _team_id: &Uuid) -> Result<Option<String>, Infallible> {
        Ok(None)
    }

    async fn team_owner(
        &self,
        _team_id: &Uuid,
    ) -> Result<Option<MacroUserIdStr<'static>>, Infallible> {
        Ok(None)
    }

    async fn team_enterprise_status(&self, _team_id: &Uuid) -> Result<bool, Infallible> {
        Ok(false)
    }

    async fn team_members(&self, _team_id: &Uuid) -> Result<Vec<TeamSeat>, Infallible> {
        Ok(Vec::new())
    }

    async fn is_seat_included(
        &self,
        _team_id: &Uuid,
        _user: &MacroUserIdStr<'_>,
    ) -> Result<bool, Infallible> {
        Ok(false)
    }

    async fn stripe_customer_id(
        &self,
        _user: &MacroUserIdStr<'_>,
    ) -> Result<Option<String>, Infallible> {
        Ok(None)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn configured_recorders_preserve_analytics_and_count_only_enabled_billable_usage(
    pool: PgPool,
) {
    use ai_billing_core::{BillingPeriod, UsageReader, cost_cents};
    use {ai_usage_core::UsageApiParams, ai_usage_core::UsageContext, ai_usage_core::UsageRepo};
    use std::time::Duration;

    let user = MacroUserIdStr::try_from("macro|quota@example.com".to_owned()).unwrap();
    let disabled = ai_usage_outbound::composition::pg_recorder_with_enforcement(
        pool.clone(),
        AiUsageEnforcement::Disabled,
    );
    let enabled = ai_usage_outbound::composition::pg_recorder_with_enforcement(
        pool.clone(),
        AiUsageEnforcement::Enabled,
    );
    for (recorder, context) in [
        (
            ai_usage_outbound::composition::pg_recorder(pool.clone()),
            UsageContext::new(AiFeature::Chat, user.clone()),
        ),
        (disabled, UsageContext::new(AiFeature::Chat, user.clone())),
        (
            enabled.clone(),
            UsageContext::new(AiFeature::Chat, user.clone()),
        ),
        (
            enabled.clone(),
            UsageContext::new(AiFeature::Memory, user.clone()),
        ),
        (enabled, UsageContext::system(AiFeature::Chat)),
    ] {
        assert!(recorder.tracking().is_some());
        recorder.record(context.into_event(
            "claude-opus-5".into(),
            ai_usage_core::UsageAmount::Tokens {
                input: 1_000_000,
                output: 0,
                cache_read: 0,
                cache_write: 0,
            },
        ));
    }

    let analytics = ai_usage_outbound::PgUsageRepo::new(pool.clone());
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if analytics
                .query_usage(&UsageApiParams::default())
                .await
                .unwrap()
                .len()
                == 5
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("all analytics writes must finish, including uncounted usage");

    let usage = PgUsageReader::new(pool)
        .usage_cost_cents_by_user(
            &[user.clone(), ai_usage_core::SYSTEM_USER_ID.clone()],
            BillingPeriod::current(None, chrono::Utc::now()),
        )
        .await
        .unwrap();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].user, user);
    assert_eq!(usage[0].used_cents, cost_cents(5.0));
}

#[tokio::test]
async fn configured_composition_skips_billing_only_for_disabled_or_exempt_work() {
    // A closed pool makes every billing access fail immediately, without relying
    // on a database, network port, or the process environment.
    let pool = sqlx::postgres::PgPoolOptions::new()
        .connect_lazy("postgres://localhost/unused")
        .unwrap();
    pool.close().await;
    let user = MacroUserIdStr::try_from("macro|quota@example.com".to_owned()).unwrap();
    let disabled = pg_admission_service(
        pool.clone(),
        NoTeams,
        AiUsageEnforcement::Disabled,
        crate::pricing_fixture::pricing(),
    );
    assert_eq!(disabled.admit(&user, AiFeature::Chat).await, Ok(()));

    let enabled = pg_admission_service(
        pool.clone(),
        NoTeams,
        AiUsageEnforcement::Enabled,
        crate::pricing_fixture::pricing(),
    );
    for feature in ai_usage_core::NON_BILLABLE_AI_FEATURES {
        assert_eq!(enabled.admit(&user, feature).await, Ok(()));
    }
    assert_eq!(
        enabled
            .admit(&ai_usage_core::SYSTEM_USER_ID, AiFeature::Chat)
            .await,
        Ok(())
    );
    assert_eq!(
        enabled.admit(&user, AiFeature::Chat).await,
        Err(AiAdmissionError::Unavailable)
    );
}
