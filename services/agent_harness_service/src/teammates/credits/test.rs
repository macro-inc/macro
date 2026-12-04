use axum::{
    Router,
    body::{Body, to_bytes},
    http::Request,
};
use chrono::TimeZone;
use feature_flags::{FlagSnapshot, FlagValue, outbound::fake::FakeFeatureFlags};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use teammate_billing::domain::credits::{CreditPauseStore, NewCreditPause};
use tower::ServiceExt;

use super::*;
use crate::anthropic_gateway::brain::{BrainAuthenticator, BrainCaller, BrainLookup, BrainRollout};
use crate::teammates::{HarnessTeams, issue_reports, router, wakes, work_log};

const AGENT: &str = "macro|agent@example.com";
const CREATOR: &str = "macro|creator@example.com";
const KEY: &str = "mak_agent";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// Knows [`KEY`], the agent's.
struct OneAgent;

impl BrainAuthenticator for OneAgent {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            Ok((key == KEY).then(|| BrainCaller {
                user_id: user(AGENT),
                team_id: Uuid::from_u128(0x7ea),
                payer: user(CREATOR),
            }))
        })
    }
}

/// Never asked: the route reads closed pauses only.
struct NoStandings;

impl AiStandingReader for NoStandings {
    fn standing<'a>(
        &'a self,
        _user: &'a MacroUserIdStr<'_>,
        _feature: AiFeature,
    ) -> ai_billing::StandingFuture<'a> {
        Box::pin(async { Err(AiAdmissionError::Unavailable) })
    }
}

fn rollout() -> BrainRollout {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(user(AGENT), user(CREATOR));
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user(CREATOR),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    BrainRollout::new(creators, flags)
}

fn routes(pool: &sqlx::PgPool) -> Router {
    let access = Arc::new(
        entity_access::domain::service::EntityAccessServiceImpl::new(
            entity_access::outbound::PgAccessRepository::new(pool.clone()),
        ),
    );
    router(TeammateRoutes {
        wakes: wakes(pool.clone()),
        work_log: work_log(
            pool.clone(),
            Arc::clone(&access),
            HarnessTeams::new(pool.clone(), Arc::clone(&access)),
        ),
        credit_pauses: credit_pauses(pool.clone(), Arc::new(NoStandings)),
        issue_reports: issue_reports(
            pool.clone(),
            HarnessTeams::new(pool.clone(), Arc::clone(&access)),
            macro_env::Environment::Local,
            None,
        ),
        brains: Arc::new(OneAgent),
        rollout: rollout(),
    })
}

fn read(key: &str, body: &str) -> Request<Body> {
    Request::post("/brain/teammate/usage-restored")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap()
}

async fn json(response: Response) -> (StatusCode, serde_json::Value) {
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../fixtures", scripts("credit_pauses"))
)]
async fn the_runtime_reads_its_restored_usage_after_its_cursor(pool: sqlx::PgPool) {
    let store = PgCreditPauses::new(pool.clone());
    let at = |hour| {
        chrono::Utc
            .with_ymd_and_hms(2026, 11, 20, hour, 0, 0)
            .single()
            .unwrap()
    };
    let mut ids = Vec::new();
    for (hour, reason, remaining_minor) in [
        (9, RestoreReason::CreditsAdded, Some(1234)),
        (11, RestoreReason::AllowanceReset, None),
    ] {
        let pause = NewCreditPause {
            id: Uuid::now_v7(),
            agent: user(AGENT),
            denial: CreditDenial::AllowanceExhausted,
            paused_at: at(hour),
        };
        store.open(&pause).await.unwrap();
        let restored = UsageRestored {
            id: Uuid::now_v7(),
            restored_at: at(hour + 1),
            reason,
            remaining_minor,
        };
        store.close(pause.id, &restored).await.unwrap();
        ids.push(restored.id);
    }
    let app = routes(&pool);

    let (status, body) = json(
        app.clone()
            .oneshot(read(KEY, r#"{"after":null}"#))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        serde_json::json!({ "events": [
            {
                "id": ids[0],
                "restoredAt": "2026-11-20T10:00:00Z",
                "reason": "credits_added",
                "remaining": { "minor": 1234, "currency": "USD" },
            },
            {
                "id": ids[1],
                "restoredAt": "2026-11-20T12:00:00Z",
                "reason": "allowance_reset",
                "remaining": null,
            },
        ]})
    );

    let (_, body) = json(
        app.clone()
            .oneshot(read(KEY, &format!(r#"{{"after":"{}"}}"#, ids[1])))
            .await
            .unwrap(),
    )
    .await;
    assert_eq!(body, serde_json::json!({ "events": [] }));

    let (status, _) = json(app.oneshot(read("mak_other", "{}")).await.unwrap()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}
