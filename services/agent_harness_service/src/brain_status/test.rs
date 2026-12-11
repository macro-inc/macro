use std::sync::Mutex;

use axum::{body::Body, http::Request};
use chrono::{DateTime, DurationRound as _};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::{Value, json};
use sqlx::PgPool;
use team_agents_core::activity::DirectMessageViewers;
use tower::ServiceExt;
use uuid::Uuid;
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};
use {team_agents_core::activity::Activity, team_agents_core::activity::DmPush};

use super::*;
use crate::anthropic_gateway::brain::{BrainCaller, BrainLookup};

const AGENT: &str = "macro|bot@agents.macro.invalid";
const TEAM: Uuid = Uuid::from_u128(7);
const WITH_ADA: Uuid = Uuid::from_u128(1);

/// `mak_agent` is [`AGENT`]; every other key is no agent's.
struct OneAgent;

impl BrainAuthenticator for OneAgent {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            Ok((key == "mak_agent").then(|| BrainCaller {
                user_id: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
                team_id: TEAM,
                payer: MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
            }))
        })
    }
}

#[derive(Debug, thiserror::Error)]
#[error("fake failure")]
struct FakeError;

/// Records every write; each one counts as a change.
#[derive(Default, Clone)]
struct RecordingStore {
    written: Arc<Mutex<Vec<(String, ActivityKind, Option<DateTime<chrono::Utc>>)>>>,
}

impl ActivityStore for RecordingStore {
    type Err = FakeError;

    async fn write(
        &self,
        _agent: &MacroUserIdStr<'_>,
        line: &ActivityLine,
        kind: ActivityKind,
        listening_until: Option<DateTime<chrono::Utc>>,
    ) -> Result<Option<Activity>, FakeError> {
        self.written
            .lock()
            .unwrap()
            .push((line.as_str().to_owned(), kind, listening_until));
        Ok(Some(Activity {
            line: line.clone(),
            kind,
            at: DateTime::UNIX_EPOCH,
            listening_until,
        }))
    }

    async fn read(&self, _agent: &MacroUserIdStr<'_>) -> Result<Option<Activity>, FakeError> {
        Ok(None)
    }
}

/// Nobody on the screen; Ada has her direct message with the agent open.
struct AdaViewsTheDm;

impl DirectMessageViewers for AdaViewsTheDm {
    type Err = FakeError;

    async fn direct_messages(&self, _agent: &MacroUserIdStr<'_>) -> Result<Vec<Uuid>, FakeError> {
        Ok(vec![WITH_ADA])
    }

    async fn viewers(&self, _channel: Uuid) -> Result<Vec<MacroUserIdStr<'static>>, FakeError> {
        Ok(vec![
            MacroUserIdStr::parse_from_str("macro|ada@example.com")
                .unwrap()
                .into_owned(),
        ])
    }
}

impl ActivityAudience for AdaViewsTheDm {
    async fn screen_watched(
        &self,
        _team_id: Uuid,
        _agent: &MacroUserIdStr<'_>,
    ) -> Result<bool, FakeError> {
        Ok(false)
    }

    async fn push(&self, _pushes: Vec<DmPush>) -> Result<(), FakeError> {
        Ok(())
    }
}

const CREATOR: &str = "macro|admin@example.com";

#[tokio::test]
async fn an_agent_reports_its_line_and_learns_who_watches() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));

    let response = router
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_agent")
                .body(Body::from(
                    r#"{"line": "  Reading the inbox ", "kind": "working"}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"watched": true, "screen": false, "dm": true}));
    assert_eq!(
        *store.written.lock().unwrap(),
        vec![("Reading the inbox".to_owned(), ActivityKind::Working, None)]
    );
}

#[tokio::test]
async fn a_null_line_only_asks_who_watches() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));

    let response = router
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_agent")
                .body(Body::from(r#"{"line": null, "kind": "idle"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"watched": true, "screen": false, "dm": true}));
    assert!(store.written.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_bad_line_or_kind_is_refused_and_writes_nothing() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));
    let too_long = format!(r#"{{"line": "{}", "kind": "working"}}"#, "a".repeat(81));

    for body in [
        r#"{"line": "   ", "kind": "working"}"#,
        r#"{"line": "Reading\nthe inbox", "kind": "working"}"#,
        too_long.as_str(),
        r#"{"line": "Reading", "kind": "sleeping"}"#,
        r#"{"line": "Reading"}"#,
    ] {
        let response = router
            .clone()
            .oneshot(
                Request::post("/brain/status")
                    .header("content-type", "application/json")
                    .header("authorization", "Bearer mak_agent")
                    .body(Body::from(body.to_owned()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let refused: Value = serde_json::from_slice(
            &axum::body::to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(refused["error"].is_string());
    }
    assert!(store.written.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_an_agents_key_may_report() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));

    let response = router
        .clone()
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .body(Body::from(r#"{"line": "Reading", "kind": "working"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let missing = response.status();
    let response = router
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_someone")
                .body(Body::from(r#"{"line": "Reading", "kind": "working"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let unknown = response.status();

    assert_eq!(missing, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
    assert!(store.written.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_agent_whose_creator_has_teammates_off_is_refused() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(false),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));

    let response = router
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_agent")
                .body(Body::from(r#"{"line": "Reading", "kind": "working"}"#))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(store.written.lock().unwrap().is_empty());
}

/// The route as `run` builds it, on the agent's real key, answers at once
/// while a person drives the agent's computer: every other brain route
/// would wait for the hand-back.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_report_is_not_held_while_a_person_drives(pool: PgPool) {
    use user_api_key_core::ports::UserApiKeysRepo as _;
    use {user_api_key_core::models::UserApiKey, user_api_key_core::models::UserApiKeyId};

    let admin = Uuid::from_u128(0x11);
    let bot = Uuid::from_u128(0x22);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'admin@example.com', 'admin@example.com', 'cus_admin'),
               ($2, 'bot@agents.macro.invalid', 'bot@agents.macro.invalid', 'cus_bot')
        "#,
        admin,
        bot,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id)
        VALUES ('macro|admin@example.com', 'admin@example.com', $1),
               ('macro|bot@agents.macro.invalid', 'bot@agents.macro.invalid', $2)
        "#,
        admin,
        bot,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|admin@example.com')",
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO team_agents (user_id, team_id, created_by, persona_seed, purchase_key)
        VALUES ('macro|bot@agents.macro.invalid', $1, 'macro|admin@example.com',
                '{"name": "Bot", "job_description": "", "personality": ""}', 'invite-1')
        "#,
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();
    user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo::new(pool.clone())
        .insert_key(
            &MacroUserIdStr::parse_from_str(AGENT).unwrap(),
            UserApiKeyId::generate(),
            "agent",
            &UserApiKey::from_raw("mak_bot").hash(),
            None,
        )
        .await
        .unwrap();
    // A person drives the agent's computer for the next hour.
    let (session, harness, computer) = (Uuid::now_v7(), Uuid::now_v7(), Uuid::now_v7());
    sqlx::query!(
        "INSERT INTO computer_screen_sessions (id, harness_id, computer_id, user_id, transport, surface, mode)
         VALUES ($1, $2, $3, 'macro|admin@example.com', 'vnc', 'desktop', 'drive')",
        session,
        harness,
        computer,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO computer_screen_driver_leases
             (computer_id, harness_id, session_id, user_id, agent_user_id, expires_at)
         VALUES ($1, $2, $3, 'macro|admin@example.com', $4, now() + interval '1 hour')",
        computer,
        harness,
        session,
        AGENT,
    )
    .execute(&pool)
    .await
    .unwrap();
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let router = router(BrainStatus::new(
        pool,
        BrainRollout::new(creators, flags),
        ActivityReports::new(RecordingStore::default(), AdaViewsTheDm),
    ));

    let response = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        router.oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_bot")
                .body(Body::from(r#"{"line": null, "kind": "working"}"#))
                .unwrap(),
        ),
    )
    .await
    .expect("the report was held")
    .unwrap();
    let status = response.status();
    let body: Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["watched"], true);
}

#[tokio::test]
async fn an_agent_listening_reports_until_when_and_a_far_end_is_refused() {
    let mut creators = agent_credentials::FakeAgentCreators::default();
    creators.set(
        MacroUserIdStr::parse_from_str(AGENT).unwrap().into_owned(),
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
    );
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        MacroUserIdStr::parse_from_str(CREATOR)
            .unwrap()
            .into_owned(),
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(true),
        )])),
    );
    let store = RecordingStore::default();
    let router = router(BrainStatus::with_authenticator(
        Arc::new(OneAgent),
        BrainRollout::new(creators, flags),
        ActivityReports::new(store.clone(), AdaViewsTheDm),
    ));
    let until = (chrono::Utc::now() + chrono::TimeDelta::minutes(10))
        .duration_trunc(chrono::TimeDelta::seconds(1))
        .unwrap();
    let far = chrono::Utc::now() + chrono::TimeDelta::hours(2);

    let listening = router
        .clone()
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_agent")
                .body(Body::from(
                    json!({
                        "line": "Listening to a video",
                        "kind": "working",
                        "listening_until": until,
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let refused = router
        .oneshot(
            Request::post("/brain/status")
                .header("content-type", "application/json")
                .header("authorization", "Bearer mak_agent")
                .body(Body::from(
                    json!({
                        "line": "Listening to a video",
                        "kind": "working",
                        "listening_until": far,
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(listening.status(), StatusCode::OK);
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        *store.written.lock().unwrap(),
        vec![(
            "Listening to a video".to_owned(),
            ActivityKind::Working,
            Some(until)
        )]
    );
}
