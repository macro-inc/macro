use std::time::Duration;

use axum::response::IntoResponse;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use super::*;

const AGENT: &str = "macro|scout@example.com";

/// Always the agent, without looking anything up.
struct TheAgent;

impl BrainAuthenticator for TheAgent {
    fn authenticate<'a>(&'a self, _key: &'a str) -> BrainLookup<'a> {
        Box::pin(async {
            Ok(Some(BrainCaller {
                user_id: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
                team_id: Uuid::nil(),
                payer: MacroUserIdStr::try_from(AGENT.to_owned()).unwrap(),
            }))
        })
    }
}

/// A person drives the agent's computer for the next hour.
async fn driven(pool: &PgPool) {
    let session = Uuid::now_v7();
    let (harness, computer) = (Uuid::now_v7(), Uuid::now_v7());
    sqlx::query!(
        "INSERT INTO computer_screen_sessions (id, harness_id, computer_id, user_id, transport, surface, mode)
         VALUES ($1, $2, $3, 'macro|alice@example.com', 'vnc', 'desktop', 'drive')",
        session,
        harness,
        computer,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO computer_screen_driver_leases
             (computer_id, harness_id, session_id, user_id, agent_user_id, expires_at)
         VALUES ($1, $2, $3, 'macro|alice@example.com', $4, now() + interval '1 hour')",
        computer,
        harness,
        session,
        AGENT,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_shutdown_answers_a_held_brain_at_once(pool: PgPool) {
    driven(&pool).await;
    let shutdown = CancellationToken::new();
    let brains = HeldBrains::new(
        Arc::new(TheAgent),
        crate::computers::screen::test_screens(pool).await,
        shutdown.clone(),
    );

    let held = tokio::spawn(async move { brains.authenticate("mak_key").await.map(|_| ()) });
    shutdown.cancel();
    let answered = tokio::time::timeout(Duration::from_secs(10), held)
        .await
        .expect("the held request outlived the shutdown")
        .unwrap();

    assert!(
        matches!(answered, Err(BrainLookupError::Held { retry_after }) if retry_after == HELD_RETRY_AFTER),
        "{answered:?}"
    );
}

/// Refuses every payer: out of AI credits.
struct OutOfCredits;

impl AiAdmissionService for OutOfCredits {
    fn admit<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        _feature: AiFeature,
    ) -> ai_billing_core::AdmissionFuture<'a> {
        Box::pin(async {
            Err(ai_billing_core::AiAdmissionError::Denied(
                DenyReason::FreeAllowanceExhausted,
            ))
        })
    }
}

/// Agent teammates on for the agent, its own creator here.
fn rollout_on() -> BrainRollout {
    let agent = MacroUserIdStr::try_from(AGENT.to_owned()).unwrap();
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(agent.clone(), agent.clone());
    let mut flags = feature_flags_outbound::fake::FakeFeatureFlags::default();
    flags.set(
        agent,
        Ok(feature_flags_core::FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            feature_flags_core::FlagValue::Boolean(true),
        )])),
    );
    BrainRollout::new(creators, flags)
}

#[tokio::test]
async fn a_payer_out_of_credits_pauses_the_teammate_and_is_coded() {
    let pauses = Arc::new(crate::teammates::RecordedPauses::default());
    let access = BrainAccess {
        brains: Arc::new(TheAgent),
        rollout: rollout_on(),
        admission: Arc::new(OutOfCredits),
        credit_pauses: pauses.clone(),
    };

    let refusal = access.authorize_key("mak_key").await.unwrap_err();

    assert_eq!(
        refusal,
        BrainRefusal::OutOfAiCredits(DenyReason::FreeAllowanceExhausted)
    );
    assert_eq!(refusal.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        *pauses.0.lock().unwrap(),
        vec![(
            AGENT.to_owned(),
            AGENT.to_owned(),
            DenyReason::FreeAllowanceExhausted
        )]
    );
    let response = refusal.with_headers(StatusCode::FORBIDDEN.into_response());
    assert_eq!(response.headers()["x-macro-refusal"], "out_of_ai_credits");
}
