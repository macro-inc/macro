use std::sync::Mutex;

use ai_billing_core::DisabledAiAdmissionService;
use axum::{body::Body, http::Request};
use capsolver_emulator::{CapsolverEmulator, Outcome, RecognitionScript, RecognitionType};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::{Value, json};
use sqlx::PgPool;
use tower::ServiceExt;
use {
    ai_usage_core::AiFeature, ai_usage_core::FinancialFuture, ai_usage_core::TrackedInvocation,
    ai_usage_core::UsageAmount, ai_usage_core::UsageEvent, ai_usage_core::UsageRecorder,
    ai_usage_core::UsageTracking,
};
use {ai_usage_core::financial::FinalizeInvocation, ai_usage_core::financial::WriteDisposition};
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_core::fake::FakeFeatureFlags,
};
use {
    feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue,
    feature_flags_outbound::fake::FakeFeatureFlags,
};

use super::recognitions::{ReadAnswer, RecognitionAnswer};
use super::solves::{Created, Polled, SolverError, TaskId};
use super::*;
use crate::anthropic_gateway::brain::{
    BrainAuthenticator, BrainCaller, BrainLookup, BrainLookupError, BrainRollout,
};
use crate::solver_runs::pg::PgSolverRuns;

use crate::solver_runs::test::{AGENT, OTHER_AGENT};
const CREATOR: &str = "macro|admin@macro.com";
const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);
const SOLVE: Uuid = Uuid::from_u128(0x0193_a1b2_0000_4000_8000_0000_0000_0001);

/// `mak_agent` is [`AGENT`], `mak_other` is [`OTHER_AGENT`].
struct TwoAgents;

impl BrainAuthenticator for TwoAgents {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        Box::pin(async move {
            let agent = match key {
                "mak_agent" => AGENT,
                "mak_other" => OTHER_AGENT,
                _ => return Ok(None),
            };
            Ok(Some(BrainCaller {
                user_id: MacroUserIdStr::parse_from_str(agent).unwrap().into_owned(),
                team_id: TEAM,
                payer: MacroUserIdStr::parse_from_str(CREATOR)
                    .unwrap()
                    .into_owned(),
            }))
        })
    }
}

/// Agent teammates on or off for [`CREATOR`], who invited both agents.
fn rollout(on: bool) -> BrainRollout {
    let creator = MacroUserIdStr::parse_from_str(CREATOR)
        .unwrap()
        .into_owned();
    let mut creators = agent_credentials::FakeAgentCreators::default();
    for agent in [AGENT, OTHER_AGENT] {
        creators.set(
            MacroUserIdStr::parse_from_str(agent).unwrap().into_owned(),
            creator.clone(),
        );
    }
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        creator,
        Ok(FlagSnapshot::new([(
            agent_credentials::AGENT_TEAMMATES_FLAG.into(),
            FlagValue::Boolean(on),
        )])),
    );
    BrainRollout::new(creators, flags)
}

/// Usage events, and the tracking journal's observations.
#[derive(Default)]
struct RecordingUsage {
    events: Mutex<Vec<UsageEvent>>,
    tracked: Arc<Observations>,
}

impl RecordingUsage {
    fn events(&self) -> std::sync::MutexGuard<'_, Vec<UsageEvent>> {
        self.events.lock().unwrap()
    }
}

impl UsageRecorder for RecordingUsage {
    fn tracking(&self) -> Option<Arc<dyn UsageTracking>> {
        Some(self.tracked.clone())
    }

    fn record(&self, event: UsageEvent) {
        self.events.lock().unwrap().push(event);
    }
}

/// Every observation begun and finalized.
#[derive(Default)]
struct Observations {
    begins: Mutex<Vec<TrackedInvocation>>,
    finals: Mutex<Vec<FinalizeInvocation>>,
}

impl UsageTracking for Observations {
    fn begin(&self, request: TrackedInvocation) -> FinancialFuture<'_, WriteDisposition> {
        self.begins.lock().unwrap().push(request);
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }

    fn finalize(&self, evidence: FinalizeInvocation) -> FinancialFuture<'_, WriteDisposition> {
        self.finals.lock().unwrap().push(evidence);
        Box::pin(async { Ok(WriteDisposition::Inserted) })
    }
}

fn access(on: bool) -> BrainAccess {
    BrainAccess {
        brains: Arc::new(TwoAgents),
        rollout: rollout(on),
        admission: Arc::new(DisabledAiAdmissionService),
        credit_pauses: Arc::new(crate::teammates::RecordedPauses::default()),
    }
}

/// Polls every 10 ms and gives up after a second.
/// Fast polling, and the charge on, so the billing path is exercised.
const FAST: SolveLimits = SolveLimits {
    concurrent: 1,
    hourly: 20,
    daily: 100,
    poll_interval: Duration::from_millis(10),
    max_wait: Duration::from_secs(1),
    recognize_wait: Duration::from_secs(1),
    recognize_concurrent: 1,
    charge_users: true,
};

/// Room for every solve a test makes on one run.
const ROOMY: RunLimits = RunLimits {
    lifetime: Duration::from_secs(6 * 60),
    model_calls: 16,
    model_calls_in_flight: 2,
    solves: 10,
    recognitions: 10,
    concurrent: 1,
    hourly: 20,
    daily: 100,
};

/// Held shared by every test here and the adapter's, and exclusively by the
/// telemetry tests: a thread-local subscriber misses spans whose callsites
/// another thread hits at the same time.
pub(crate) static GATEWAY_CALLSITES: tokio::sync::RwLock<()> = tokio::sync::RwLock::const_new(());

/// Every key is held: a person drives the agent's computer past the bound.
struct Held;

impl BrainAuthenticator for Held {
    fn authenticate<'a>(&'a self, _key: &'a str) -> BrainLookup<'a> {
        Box::pin(async {
            Err(BrainLookupError::Held {
                retry_after: std::time::Duration::from_secs(10),
            })
        })
    }
}

#[tokio::test]
async fn a_held_agent_is_answered_503_with_retry_after() {
    let access = BrainAccess {
        brains: Arc::new(Held),
        rollout: rollout(true),
        admission: Arc::new(DisabledAiAdmissionService),
        credit_pauses: Arc::new(crate::teammates::RecordedPauses::default()),
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::AUTHORIZATION,
        axum::http::HeaderValue::from_static("Bearer mak_agent"),
    );
    let refused = access.authorize(&headers).await.unwrap_err();
    assert_eq!(
        refused,
        BrainRefusal::Held {
            retry_after: std::time::Duration::from_secs(10)
        }
    );
    let response = brain_refused(&tracing::Span::none(), refused);
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(response.headers()[axum::http::header::RETRY_AFTER], "10");
}

/// Both agents exist, so their runs and solves can be stored. Hold the
/// answer for the whole test.
async fn agents(pool: &PgPool) -> tokio::sync::RwLockReadGuard<'static, ()> {
    let callsites = GATEWAY_CALLSITES.read().await;
    insert_agents(pool).await;
    callsites
}

async fn insert_agents(pool: &PgPool) {
    for agent in [AGENT, OTHER_AGENT] {
        crate::solver_runs::test::insert_agent(pool, agent)
            .await
            .unwrap();
    }
}

fn ledgers(pool: &PgPool, limits: SolveLimits) -> Ledgers {
    let runs = Arc::new(PgSolverRuns::new(pool.clone(), ROOMY));
    Ledgers {
        runs: runs.clone(),
        solves: runs.clone(),
        recognitions: runs,
        run_limits: ROOMY,
        solve_limits: limits,
        tasks: tokio_util::task::TaskTracker::new(),
    }
}

/// A gateway with no residential pool: every solve is proxyless.
fn gateway_with<Solver: CaptchaSolver>(
    pool: &PgPool,
    solver: Solver,
    limits: SolveLimits,
) -> (Router, Arc<RecordingUsage>) {
    gateway_exiting(pool, solver, Arc::new(NoPool), limits)
}

fn gateway_exiting<Solver: CaptchaSolver>(
    pool: &PgPool,
    solver: Solver,
    exits: Arc<dyn solves::AgentExits>,
    limits: SolveLimits,
) -> (Router, Arc<RecordingUsage>) {
    let usage = Arc::new(RecordingUsage::default());
    let gateway = CaptchaGateway::new(
        access(true),
        solver,
        exits,
        usage.clone(),
        ledgers(pool, limits),
    );
    (router(gateway), usage)
}

fn gateway_on(
    pool: &PgPool,
    emulator: &CapsolverEmulator,
    limits: SolveLimits,
) -> (Router, Arc<RecordingUsage>) {
    let solver = Capsolver::new("capsolver-key", &emulator.base_url()).unwrap();
    gateway_with(pool, solver, limits)
}

fn runs_request(key: &str) -> Request<Body> {
    Request::post("/brain/captcha/runs")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(Body::from("{}"))
        .unwrap()
}

/// Start a run for the agent `key` authenticates.
async fn start_run(app: &Router, key: &str) -> String {
    let (status, body) = answer(app, runs_request(key)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["outcome"], "started", "{body}");
    body["runId"].as_str().unwrap().to_owned()
}

fn solve_request(key: &str, run: &str, body: Value) -> Request<Body> {
    Request::post("/brain/captcha/solve")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .header("x-macro-solver-run", run)
        .body(Body::from(body.to_string()))
        .unwrap()
}

async fn answer(app: &Router, request: Request<Body>) -> (StatusCode, Value) {
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recaptcha_v2_is_solved_from_its_page_without_query_and_billed_once(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let (status, body) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": {
                    "kind": "recaptchaV2",
                    "pageUrl": "https://user:pass@shop.example.com/checkout?cart=42#pay",
                    "siteKey": "6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI",
                    "invisible": true,
                    "dataS": "s-value",
                    "action": "checkout",
                },
            }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    let tasks = emulator.created_tasks();
    assert_eq!(tasks.len(), 1);
    let task_id = tasks[0].task_id.clone().unwrap();
    assert_eq!(
        body,
        json!({
            "outcome": "solved",
            "token": format!("emulated-token-{task_id}"),
            "userAgent": "Mozilla/5.0 (X11; Linux x86_64) CapsolverEmulator/1.0",
            "taskId": task_id,
        })
    );
    assert!(tasks[0].client_key_sent);
    assert_eq!(
        tasks[0].task,
        json!({
            "type": "ReCaptchaV2TaskProxyLess",
            "websiteURL": "https://shop.example.com/checkout",
            "websiteKey": "6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI",
            "isInvisible": true,
            "pageAction": "checkout",
            "recaptchaDataSValue": "s-value",
        })
    );
    let events = usage.events();
    assert_eq!(events.len(), 1);
    // Billed to the agent's creator, kept per agent.
    assert_eq!(events[0].user.as_ref(), CREATOR);
    assert_eq!(
        events[0].agent_user_id.as_ref().map(|agent| agent.as_ref()),
        Some(AGENT)
    );
    assert_eq!(events[0].feature, AiFeature::AgentSession);
    assert_eq!(events[0].model, "capsolver-recaptcha-v2");
    assert_eq!(
        events[0].amount,
        UsageAmount::ProviderCredits { credits: 1 }
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn enterprise_and_turnstile_challenges_send_their_own_task_shapes(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("turnstile-key", Outcome::ProcessingThenReady { polls: 2 });
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let (_, enterprise) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(1),
                "challenge": {
                    "kind": "recaptchaV2", "pageUrl": "https://example.com/", "siteKey": "v2e-key",
                    "enterprise": true, "dataS": "s-value",
                },
            }),
        ),
    )
    .await;
    let (_, v3) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(2),
                "challenge": {
                    "kind": "recaptchaV3", "pageUrl": "https://example.com/", "siteKey": "v3-key",
                    "action": "login", "enterprise": true,
                },
            }),
        ),
    )
    .await;
    let (_, turnstile) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(3),
                "challenge": {
                    "kind": "turnstile", "pageUrl": "http://example.com/form", "siteKey": "turnstile-key",
                    "action": "signup", "cdata": "c-data",
                },
            }),
        ),
    )
    .await;

    for body in [&enterprise, &v3, &turnstile] {
        assert_eq!(body["outcome"], "solved");
    }
    let tasks = emulator.created_tasks();
    assert_eq!(
        tasks[0].task,
        json!({
            "type": "ReCaptchaV2EnterpriseTaskProxyLess",
            "websiteURL": "https://example.com/",
            "websiteKey": "v2e-key",
            "enterprisePayload": { "s": "s-value" },
        })
    );
    assert_eq!(
        tasks[1].task,
        json!({
            "type": "ReCaptchaV3EnterpriseTaskProxyLess",
            "websiteURL": "https://example.com/",
            "websiteKey": "v3-key",
            "pageAction": "login",
        })
    );
    assert_eq!(
        tasks[2].task,
        json!({
            "type": "AntiTurnstileTaskProxyLess",
            "websiteURL": "http://example.com/form",
            "websiteKey": "turnstile-key",
            "metadata": { "action": "signup", "cdata": "c-data" },
        })
    );
    let turnstile_task = tasks[2].task_id.clone().unwrap();
    assert_eq!(emulator.polls(&turnstile_task), Some(3));
    assert_eq!(
        turnstile["token"],
        format!("emulated-token-{turnstile_task}")
    );
    let models: Vec<String> = usage
        .events()
        .iter()
        .map(|event| event.model.clone())
        .collect();
    assert_eq!(
        models,
        [
            "capsolver-recaptcha-v2-enterprise",
            "capsolver-recaptcha-v3-enterprise",
            "capsolver-turnstile",
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_unsolved_outcome_is_reported_and_none_is_billed(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("unsolvable", Outcome::Unsolvable);
    emulator.set_outcome("vendor-timeout", Outcome::Timeout);
    emulator.set_outcome("limited", Outcome::RateLimited);
    emulator.set_outcome("broke", Outcome::ZeroBalance);
    // Long enough that a slow runner never turns an answer into a timeout.
    let (app, usage) = gateway_on(
        &pool,
        &emulator,
        SolveLimits {
            max_wait: Duration::from_secs(60),
            ..FAST
        },
    );
    let run = start_run(&app, "mak_agent").await;

    for (solve, (site_key, expected)) in (1_u128..).zip([
        ("unsolvable", json!({ "outcome": "unsolvable" })),
        ("vendor-timeout", json!({ "outcome": "timeout" })),
        (
            "limited",
            json!({ "outcome": "vendorError", "kind": "rateLimited" }),
        ),
        (
            "broke",
            json!({ "outcome": "vendorError", "kind": "outOfBalance" }),
        ),
    ]) {
        let (status, body) = answer(
            &app,
            solve_request(
                "mak_agent",
                &run,
                json!({
                    "solveId": Uuid::from_u128(solve),
                    "challenge": { "kind": "recaptchaV3", "pageUrl": "https://example.com/", "siteKey": site_key },
                }),
            ),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{site_key}");
        assert_eq!(body, expected, "{site_key}");
    }

    assert_eq!(emulator.created_tasks().len(), 4);
    assert!(usage.events().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_task_still_processing_at_the_deadline_times_out_unbilled(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("forever", Outcome::Processing);
    let (app, usage) = gateway_on(
        &pool,
        &emulator,
        SolveLimits {
            max_wait: Duration::from_millis(100),
            ..FAST
        },
    );
    let run = start_run(&app, "mak_agent").await;

    let (status, body) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "recaptchaV3", "pageUrl": "https://example.com/", "siteKey": "forever" },
            }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "outcome": "timeout" }));
    assert_eq!(emulator.created_tasks().len(), 1);
    assert!(usage.events().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_repeated_solve_id_on_another_replica_replays_without_a_second_task(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    // Two gateways over one database, as two harness replicas are.
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let (replica, replica_usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let other_run = start_run(&replica, "mak_other").await;
    let body = json!({
        "solveId": SOLVE,
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });

    let (_, first) = answer(&app, solve_request("mak_agent", &run, body.clone())).await;
    let (_, repeated) = answer(&replica, solve_request("mak_agent", &run, body.clone())).await;
    let (status, taken) = answer(&replica, solve_request("mak_other", &other_run, body)).await;

    assert_eq!(first["outcome"], "solved");
    // The token was only in the first answer: the ledger never kept it, so
    // the repeat says to solve again, without a second task.
    assert_eq!(repeated, json!({ "outcome": "timeout" }));
    let kept = sqlx::query_scalar!("SELECT outcome FROM agent_captcha_solves")
        .fetch_one(&pool)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept["outcome"], "solved");
    assert!(kept.get("token").is_none(), "{kept}");
    assert!(kept.get("userAgent").is_none(), "{kept}");
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        taken,
        json!({ "error": "this solveId belongs to another agent", "code": "solve_id_taken" })
    );
    assert_eq!(emulator.created_tasks().len(), 1);
    assert_eq!(usage.events().len(), 1);
    assert!(replica_usage.events().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_hourly_and_daily_caps_refuse_further_solves(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    for (limits, limit) in [
        (
            SolveLimits {
                hourly: 2,
                daily: 10,
                ..FAST
            },
            "hourly",
        ),
        (
            SolveLimits {
                hourly: 10,
                daily: 2,
                ..FAST
            },
            "daily",
        ),
    ] {
        sqlx::query!("DELETE FROM agent_captcha_runs")
            .execute(&pool)
            .await
            .unwrap();
        let (app, _) = gateway_on(&pool, &emulator, limits);
        let run = start_run(&app, "mak_agent").await;
        let other_run = start_run(&app, "mak_other").await;
        let mut outcomes = Vec::new();
        for solve in 1..=3_u128 {
            let (_, body) = answer(
                &app,
                solve_request(
                    "mak_agent",
                    &run,
                    json!({
                        "solveId": Uuid::from_u128(solve),
                        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                    }),
                ),
            )
            .await;
            outcomes.push(body);
        }

        assert_eq!(outcomes[0]["outcome"], "solved", "{limit}");
        assert_eq!(outcomes[1]["outcome"], "solved", "{limit}");
        assert_eq!(
            outcomes[2],
            json!({ "outcome": "budgetExceeded", "limit": limit })
        );
        // The other agent has its own budget.
        let (_, other) = answer(
            &app,
            solve_request(
                "mak_other",
                &other_run,
                json!({
                    "solveId": Uuid::from_u128(99),
                    "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                }),
            ),
        )
        .await;
        assert_eq!(other["outcome"], "solved", "{limit}");
    }
    assert_eq!(emulator.created_tasks().len(), 6);
}

/// Says when `createTask` is called, holds it until the test opens the
/// gate, then solves.
struct GatedSolver {
    entered: Arc<tokio::sync::Notify>,
    gate: Arc<tokio::sync::Notify>,
}

impl CaptchaSolver for GatedSolver {
    async fn create_task(&self, _: &CaptchaTask) -> Result<Created, SolverError> {
        self.entered.notify_one();
        self.gate.notified().await;
        Ok(Created::Pending(TaskId::new("task-1".to_owned())))
    }

    async fn task_result(&self, _: &TaskId) -> Result<Polled, SolverError> {
        Ok(Polled::Ready(super::solves::Solution {
            token: super::solves::CaptchaToken::new("token".to_owned()),
            user_agent: None,
        }))
    }

    async fn create_recognition(
        &self,
        _: &RecognitionTask,
    ) -> Result<Created<ReadAnswer>, SolverError> {
        self.entered.notify_one();
        self.gate.notified().await;
        Ok(Created::Ready(
            TaskId::new("task-1".to_owned()),
            Ok(RecognitionAnswer::ImageToText {
                text: "read".to_owned(),
            }),
        ))
    }

    async fn recognition_result(
        &self,
        _: &RecognitionTask,
        _: &TaskId,
    ) -> Result<Polled<ReadAnswer>, SolverError> {
        unreachable!("every recognition is answered at once")
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_second_solve_while_one_runs_is_refused_and_not_remembered(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let entered = Arc::new(tokio::sync::Notify::new());
    let gate = Arc::new(tokio::sync::Notify::new());
    let (app, usage) = gateway_with(
        &pool,
        GatedSolver {
            entered: entered.clone(),
            gate: gate.clone(),
        },
        FAST,
    );
    let run = start_run(&app, "mak_agent").await;
    let first = json!({
        "solveId": Uuid::from_u128(1),
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });
    let second = json!({
        "solveId": Uuid::from_u128(2),
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });

    let running = tokio::spawn({
        let app = app.clone();
        let run = run.clone();
        let first = first.clone();
        async move { answer(&app, solve_request("mak_agent", &run, first)).await }
    });
    entered.notified().await;
    let (_, refused) = answer(&app, solve_request("mak_agent", &run, second.clone())).await;
    // Still being solved, on this replica or another: no second task, no wait.
    let (joined_status, joined) =
        answer(&app, solve_request("mak_agent", &run, first.clone())).await;
    gate.notify_one();
    let (_, solved) = running.await.unwrap();
    // The refusal was not remembered: the same id solves once a slot is free.
    gate.notify_one();
    let (_, retried) = answer(&app, solve_request("mak_agent", &run, second)).await;

    assert_eq!(
        refused,
        json!({ "outcome": "budgetExceeded", "limit": "concurrent" })
    );
    assert_eq!(joined_status, StatusCode::CONFLICT);
    assert_eq!(joined["code"], "solve_in_progress");
    assert_eq!(solved["outcome"], "solved");
    assert_eq!(retried["outcome"], "solved");
    assert_eq!(usage.events().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_answers_its_budget_and_one_is_live_per_agent(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);

    let (status, started) = answer(&app, runs_request("mak_agent")).await;
    let (_, second) = answer(&app, runs_request("mak_agent")).await;
    let (_, other) = answer(&app, runs_request("mak_other")).await;
    let (unknown, _) = answer(&app, runs_request("mak_nobody")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(started["outcome"], "started");
    assert_eq!(started["modelCalls"], 16);
    assert_eq!(started["solves"], 10);
    assert_eq!(started["recognitions"], 10);
    let run_id = Uuid::parse_str(started["runId"].as_str().unwrap()).unwrap();
    assert_eq!(run_id.get_version_num(), 7);
    let expires_at =
        chrono::DateTime::parse_from_rfc3339(started["expiresAt"].as_str().unwrap()).unwrap();
    assert!(expires_at > chrono::Utc::now() + chrono::Duration::minutes(5));
    assert_eq!(
        second,
        json!({ "outcome": "budgetExceeded", "limit": "concurrent" })
    );
    assert_eq!(other["outcome"], "started");
    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_solve_needs_a_live_run_of_its_own(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let other_run = start_run(&app, "mak_other").await;
    let body = json!({
        "solveId": SOLVE,
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });
    let mut without_run = solve_request("mak_agent", &run, body.clone());
    without_run.headers_mut().remove("x-macro-solver-run");

    let (missing, missing_body) = answer(&app, without_run).await;
    let (theirs, theirs_body) =
        answer(&app, solve_request("mak_agent", &other_run, body.clone())).await;
    sqlx::query!("UPDATE agent_captcha_runs SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let (expired, expired_body) = answer(&app, solve_request("mak_agent", &run, body)).await;

    assert_eq!(missing, StatusCode::FORBIDDEN);
    assert_eq!(missing_body["code"], "solver_run_required");
    assert_eq!(theirs, StatusCode::FORBIDDEN);
    assert_eq!(theirs_body["code"], "solver_run_required");
    assert_eq!(expired, StatusCode::FORBIDDEN);
    assert_eq!(expired_body["code"], "solver_run_expired");
    assert!(emulator.created_tasks().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_allows_two_solves(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let usage = Arc::new(RecordingUsage::default());
    let runs = Arc::new(PgSolverRuns::new(pool.clone(), RunLimits::default()));
    let app = router(CaptchaGateway::new(
        access(true),
        Capsolver::new("capsolver-key", &emulator.base_url()).unwrap(),
        Arc::new(NoPool),
        usage,
        Ledgers {
            runs: runs.clone(),
            solves: runs.clone(),
            recognitions: runs,
            run_limits: RunLimits::default(),
            solve_limits: FAST,
            tasks: tokio_util::task::TaskTracker::new(),
        },
    ));
    let run = start_run(&app, "mak_agent").await;

    let mut answers = Vec::new();
    for solve in 1..=3_u128 {
        answers.push(
            answer(
                &app,
                solve_request(
                    "mak_agent",
                    &run,
                    json!({
                        "solveId": Uuid::from_u128(solve),
                        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                    }),
                ),
            )
            .await,
        );
    }

    assert_eq!(answers[0].1["outcome"], "solved");
    assert_eq!(answers[1].1["outcome"], "solved");
    assert_eq!(answers[2].0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answers[2].1["code"], "solver_run_exhausted");
    assert_eq!(emulator.created_tasks().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_blocked_key_stops_sending_tasks_for_a_while(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    // The emulator refuses an empty key with ERROR_KEY_DENIED_ACCESS.
    let solver = Capsolver::new("", &emulator.base_url()).unwrap();
    let (app, _) = gateway_with(&pool, solver, FAST);
    let run = start_run(&app, "mak_agent").await;

    let mut outcomes = Vec::new();
    for solve in 1..=2_u128 {
        let (_, body) = answer(
            &app,
            solve_request(
                "mak_agent",
                &run,
                json!({
                    "solveId": Uuid::from_u128(solve),
                    "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                }),
            ),
        )
        .await;
        outcomes.push(body);
    }

    let blocked = json!({ "outcome": "vendorError", "kind": "keyBlocked" });
    assert_eq!(outcomes, [blocked.clone(), blocked]);
    assert_eq!(emulator.created_tasks().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn refused_callers_and_bad_challenges_never_reach_the_vendor(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let off = router(CaptchaGateway::new(
        access(false),
        Capsolver::new("capsolver-key", &emulator.base_url()).unwrap(),
        Arc::new(NoPool),
        Arc::new(RecordingUsage::default()),
        ledgers(&pool, FAST),
    ));
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let valid = json!({
        "solveId": SOLVE,
        "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
    });

    let (unknown, _) = answer(&app, solve_request("mak_nobody", &run, valid.clone())).await;
    let (teammates_off, _) = answer(&off, solve_request("mak_agent", &run, valid)).await;
    let (not_http, error) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "turnstile", "pageUrl": "javascript:alert(1)", "siteKey": "key" },
            }),
        ),
    )
    .await;
    let (no_site_key, _) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": " " },
            }),
        ),
    )
    .await;
    let (interstitial, _) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "cloudflareChallenge", "pageUrl": "https://example.com/" },
            }),
        ),
    )
    .await;

    assert_eq!(unknown, StatusCode::UNAUTHORIZED);
    assert_eq!(teammates_off, StatusCode::FORBIDDEN);
    assert_eq!(not_http, StatusCode::BAD_REQUEST);
    assert_eq!(
        error,
        json!({ "error": "pageUrl must be an absolute http(s) URL" })
    );
    assert_eq!(no_site_key, StatusCode::BAD_REQUEST);
    assert_eq!(interstitial, StatusCode::BAD_REQUEST);
    assert!(emulator.created_tasks().is_empty());
}

/// Every span field value and event recorded on this thread.
#[derive(Clone, Default)]
struct Recorded(Arc<Mutex<Vec<String>>>);

impl tracing::field::Visit for Recorded {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{}={value}", field.name()));
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .push(format!("{}={value:?}", field.name()));
    }
}

impl<Subscriber: tracing::Subscriber> tracing_subscriber::Layer<Subscriber> for Recorded {
    fn on_new_span(
        &self,
        attributes: &tracing::span::Attributes<'_>,
        _: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, Subscriber>,
    ) {
        self.0
            .lock()
            .unwrap()
            .push(format!("span={}", attributes.metadata().name()));
        attributes.record(&mut self.clone());
    }

    fn on_record(
        &self,
        _: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, Subscriber>,
    ) {
        values.record(&mut self.clone());
    }

    fn on_event(
        &self,
        event: &tracing::Event<'_>,
        _: tracing_subscriber::layer::Context<'_, Subscriber>,
    ) {
        event.record(&mut self.clone());
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn telemetry_records_the_host_and_outcome_but_never_the_token_site_key_or_path(pool: PgPool) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    // Callsites other tests registered without a subscriber are asked again.
    tracing::callsite::rebuild_interest_cache();

    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("site-key-unsolvable", Outcome::Unsolvable);
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    for (solve, site_key) in [(1_u128, "site-key-secret"), (2, "site-key-unsolvable")] {
        answer(
            &app,
            solve_request(
                "mak_agent",
                &run,
                json!({
                    "solveId": Uuid::from_u128(solve),
                    "challenge": {
                        "kind": "recaptchaV2",
                        "pageUrl": "https://shop.example.com/private-path?order=secret-query",
                        "siteKey": site_key,
                    },
                }),
            ),
        )
        .await;
    }

    let task_id = emulator.created_tasks()[0].task_id.clone().unwrap();
    let recorded = recorded.0.lock().unwrap().join("\n");
    assert!(
        recorded.contains("captcha.host=shop.example.com"),
        "{recorded}"
    );
    assert!(recorded.contains("captcha.outcome=solved"), "{recorded}");
    assert!(
        recorded.contains("captcha.outcome=unsolvable"),
        "{recorded}"
    );
    assert!(
        recorded.contains(&format!("captcha.task_id={task_id}")),
        "{recorded}"
    );
    for secret in [
        "emulated-token",
        "site-key",
        "private-path",
        "secret-query",
        "capsolver-key",
    ] {
        assert!(!recorded.contains(secret), "{secret} in {recorded}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_vendor_call_gets_a_span_with_its_status_but_never_a_secret(pool: PgPool) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    tracing::callsite::rebuild_interest_cache();

    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("site-key-slow", Outcome::ProcessingThenReady { polls: 1 });
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let (_, solved) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(1),
                "challenge": {
                    "kind": "recaptchaV2",
                    "pageUrl": "https://shop.example.com/private-path?order=secret-query",
                    "siteKey": "site-key-slow",
                },
            }),
        ),
    )
    .await;

    assert_eq!(solved["outcome"], "solved");
    let task_id = emulator.created_tasks()[0].task_id.clone().unwrap();
    let recorded = recorded.0.lock().unwrap().join("\n");
    let spans = |name: &str| {
        recorded
            .lines()
            .filter(|line| *line == format!("span={name}"))
            .count()
    };
    assert_eq!(spans("capsolver.create_task"), 1, "{recorded}");
    assert_eq!(spans("capsolver.get_task_result"), 2, "{recorded}");
    for expected in [
        "capsolver.status=idle",
        "capsolver.status=processing",
        "capsolver.status=ready",
        "capsolver.error_id=0",
        "http.response.status_code=200",
        "otel.kind=client",
    ] {
        assert!(recorded.contains(expected), "{expected} not in {recorded}");
    }
    assert!(
        recorded.contains(&format!("captcha.task_id={task_id}")),
        "{recorded}"
    );
    for secret in [
        "emulated-token",
        "site-key",
        "private-path",
        "secret-query",
        "capsolver-key",
    ] {
        assert!(!recorded.contains(secret), "{secret} in {recorded}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_refused_vendor_call_records_its_error_code_and_status(pool: PgPool) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    tracing::callsite::rebuild_interest_cache();

    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_outcome("key-broke", Outcome::ZeroBalance);
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(1),
                "challenge": {
                    "kind": "turnstile",
                    "pageUrl": "https://shop.example.com/",
                    "siteKey": "key-broke",
                },
            }),
        ),
    )
    .await;

    let recorded = recorded.0.lock().unwrap().join("\n");
    for expected in [
        "span=capsolver.create_task",
        "capsolver.error_id=1",
        "capsolver.error_code=ERROR_ZERO_BALANCE",
        "http.response.status_code=400",
        "otel.status_code=ERROR",
    ] {
        assert!(recorded.contains(expected), "{expected} not in {recorded}");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn two_solves_back_to_back_each_get_a_run(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);

    let mut outcomes = Vec::new();
    for solve in 1..=2_u128 {
        let run = start_run(&app, "mak_agent").await;
        let (_, solved) = answer(
            &app,
            solve_request(
                "mak_agent",
                &run,
                json!({
                    "solveId": Uuid::from_u128(solve),
                    "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                }),
            ),
        )
        .await;
        outcomes.push(solved["outcome"].clone());
        let (status, ended) = answer(
            &app,
            Request::post(format!("/brain/captcha/runs/{run}/end"))
                .header("authorization", "Bearer mak_agent")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(ended, json!({ "outcome": "ended" }));
    }

    assert_eq!(outcomes, vec![json!("solved"), json!("solved")]);
    assert_eq!(emulator.created_tasks().len(), 2);
}

fn end_request(key: &str, run: &str, body: &'static str) -> Request<Body> {
    Request::post(format!("/brain/captcha/runs/{run}/end"))
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap()
}

/// The run's `(ended, observed_outcome, observed_evidence)`.
async fn ended_run(pool: &PgPool, run: &str) -> (bool, Option<String>, Option<String>) {
    let row = sqlx::query!(
        r#"SELECT ended_at IS NOT NULL AS "ended!", observed_outcome, observed_evidence
           FROM agent_captcha_runs WHERE id = $1"#,
        Uuid::parse_str(run).unwrap()
    )
    .fetch_one(pool)
    .await
    .unwrap();
    (row.ended, row.observed_outcome, row.observed_evidence)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn ending_a_run_keeps_what_the_agent_saw_the_page_do(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);

    let injected = start_run(&app, "mak_agent").await;
    let (status, ended) = answer(
        &app,
        end_request(
            "mak_agent",
            &injected,
            r#"{"observed":{"outcome":"injected"}}"#,
        ),
    )
    .await;
    // A repeated end keeps the first outcome.
    let (again, _) = answer(
        &app,
        end_request(
            "mak_agent",
            &injected,
            r#"{"observed":{"outcome":"solved","evidence":"navigated"}}"#,
        ),
    )
    .await;

    let solved = start_run(&app, "mak_agent").await;
    // Its last solve ended it already; the agent's end still says what the page did.
    sqlx::query!(
        "UPDATE agent_captcha_runs SET ended_at = now() WHERE id = $1",
        Uuid::parse_str(&solved).unwrap()
    )
    .execute(&pool)
    .await
    .unwrap();
    let (solved_status, _) = answer(
        &app,
        end_request(
            "mak_agent",
            &solved,
            r#"{"observed":{"outcome":"solved","evidence":"challengeGone"}}"#,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(ended, json!({ "outcome": "ended" }));
    assert_eq!(again, StatusCode::OK);
    assert_eq!(
        ended_run(&pool, &injected).await,
        (true, Some("injected".to_owned()), None)
    );
    assert_eq!(solved_status, StatusCode::OK);
    assert_eq!(
        ended_run(&pool, &solved).await,
        (
            true,
            Some("solved".to_owned()),
            Some("challengeGone".to_owned())
        )
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_that_sends_no_outcome_still_ends_its_run(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);

    let first = start_run(&app, "mak_agent").await;
    let (status, ended) = answer(&app, end_request("mak_agent", &first, "{}")).await;
    let second = start_run(&app, "mak_agent").await;
    let (empty_status, _) = answer(&app, end_request("mak_agent", &second, "")).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(ended, json!({ "outcome": "ended" }));
    assert_eq!(ended_run(&pool, &first).await, (true, None, None));
    assert_eq!(empty_status, StatusCode::OK);
    assert_eq!(ended_run(&pool, &second).await, (true, None, None));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn another_agents_end_changes_nothing(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let (status, ended) = answer(
        &app,
        end_request(
            "mak_other",
            &run,
            r#"{"observed":{"outcome":"solved","evidence":"navigated"}}"#,
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(ended, json!({ "outcome": "ended" }));
    assert_eq!(ended_run(&pool, &run).await, (false, None, None));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_outcome_the_harness_cannot_read_still_ends_the_run_as_unknown(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);

    let mut ended = Vec::new();
    for body in [
        r#"{"observed":{"outcome":"probablySolved"}}"#,
        r#"{"observed":{"outcome":"solved"}}"#,
        r#"{"observed":{"outcome":"solved","evidence":"callbackRan"}}"#,
        r#"{"observed":"injected"}"#,
        r#"{"observed":{"outcome":"drop table; --"}}"#,
        "not json",
    ] {
        // Each end must free the agent's one live run for the next start.
        let run = start_run(&app, "mak_agent").await;
        let (status, answered) = answer(&app, end_request("mak_agent", &run, body)).await;
        ended.push((status, answered, ended_run(&pool, &run).await));
    }

    // Past both the route's 64 KiB limit and axum's default 2 MB one.
    let run = start_run(&app, "mak_agent").await;
    let oversized = Request::post(format!("/brain/captcha/runs/{run}/end"))
        .header("authorization", "Bearer mak_agent")
        .header("content-type", "application/json")
        .body(Body::from(" ".repeat(3 * 1024 * 1024)))
        .unwrap();
    let (status, answered) = answer(&app, oversized).await;
    ended.push((status, answered, ended_run(&pool, &run).await));

    let unknown = |kind: &str| {
        (
            StatusCode::OK,
            json!({ "outcome": "ended" }),
            (true, Some("unknown".to_owned()), Some(kind.to_owned())),
        )
    };
    assert_eq!(
        ended,
        vec![
            unknown("probablySolved"),
            unknown("solved"),
            unknown("solved"),
            unknown("injected"),
            unknown("droptable"),
            unknown("unparsed"),
            unknown("unparsed"),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn telemetry_records_the_observed_outcome_on_end_run(pool: PgPool) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    tracing::callsite::rebuild_interest_cache();

    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    answer(
        &app,
        end_request(
            "mak_agent",
            &run,
            r#"{"observed":{"outcome":"solved","evidence":"navigated"}}"#,
        ),
    )
    .await;

    let recorded = recorded.0.lock().unwrap().join("\n");
    assert!(
        recorded.contains("captcha.observed_outcome=solved"),
        "{recorded}"
    );
    assert!(
        recorded.contains("captcha.observed_evidence=navigated"),
        "{recorded}"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn with_the_charge_off_a_solve_is_observed_but_not_charged(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, usage) = gateway_on(
        &pool,
        &emulator,
        SolveLimits {
            charge_users: false,
            ..FAST
        },
    );
    let run = start_run(&app, "mak_agent").await;

    let (_, body) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
            }),
        ),
    )
    .await;

    assert_eq!(body["outcome"], "solved");
    assert!(usage.events().is_empty());
    let finals = usage.tracked.finals.lock().unwrap();
    assert_eq!(finals.len(), 1);
    assert!(finals[0].provider_request_id.is_some());
}

#[test]
fn solves_are_not_charged_to_users_by_default() {
    assert!(!SolveLimits::default().charge_users);
}

/// `image`, in base64.
const IMAGE: &str = "aW1hZ2U=";
/// `background`, in base64.
const BACKGROUND: &str = "YmFja2dyb3VuZA==";
const SIGNUP_PAGE: &str = "https://user:pass@shop.example.com/signup?invite=secret-query#form";

fn recognize_request(key: &str, run: &str, body: Value) -> Request<Body> {
    Request::post("/brain/captcha/recognize")
        .header("authorization", format!("Bearer {key}"))
        .header("content-type", "application/json")
        .header("x-macro-solver-run", run)
        .body(Body::from(body.to_string()))
        .unwrap()
}

fn tiles(recognize_id: u128) -> Value {
    json!({
        "recognizeId": Uuid::from_u128(recognize_id),
        "pageUrl": SIGNUP_PAGE,
        "kind": "recaptchaTiles",
        "image": IMAGE,
        "question": "/m/01bjv",
        "grid": "3x3",
    })
}

fn slider(recognize_id: u128) -> Value {
    json!({
        "recognizeId": Uuid::from_u128(recognize_id),
        "pageUrl": SIGNUP_PAGE,
        "kind": "vision",
        "module": "slider_1",
        "image": IMAGE,
        "imageBackground": BACKGROUND,
    })
}

fn text(recognize_id: u128) -> Value {
    json!({
        "recognizeId": Uuid::from_u128(recognize_id),
        "pageUrl": SIGNUP_PAGE,
        "kind": "imageToText",
        "image": IMAGE,
        "module": "common",
    })
}

fn scripted(outcome: Outcome, solution: Option<Value>) -> RecognitionScript {
    RecognitionScript { outcome, solution }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn each_kind_is_recognized_from_its_page_without_query_and_billed(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        scripted(
            Outcome::Ready,
            Some(json!({ "type": "multi", "objects": [6, 2, 2], "size": 3 })),
        ),
    );
    emulator.set_recognition(
        RecognitionType::VisionEngine,
        scripted(Outcome::Ready, Some(json!({ "distance": 137.5 }))),
    );
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let mut answers = Vec::new();
    for body in [tiles(1), slider(2), text(3)] {
        let (status, answered) = answer(&app, recognize_request("mak_agent", &run, body)).await;
        assert_eq!(status, StatusCode::OK, "{answered}");
        answers.push(answered);
    }

    let tasks = emulator.created_tasks();
    let task_ids: Vec<String> = tasks
        .iter()
        .map(|task| task.task_id.clone().unwrap())
        .collect();
    assert_eq!(
        answers,
        [
            json!({
                "outcome": "recognized",
                "taskId": task_ids[0],
                "answer": { "kind": "recaptchaTiles", "tiles": [2, 6] },
            }),
            json!({
                "outcome": "recognized",
                "taskId": task_ids[1],
                "answer": { "kind": "vision", "distance": 137.5 },
            }),
            json!({
                "outcome": "recognized",
                "taskId": task_ids[2],
                "answer": { "kind": "imageToText", "text": "emulated" },
            }),
        ]
    );
    let page = "https://shop.example.com/signup";
    assert_eq!(
        tasks[0].task,
        json!({ "type": "ReCaptchaV2Classification", "websiteURL": page, "image": IMAGE, "question": "/m/01bjv" })
    );
    assert_eq!(
        tasks[1].task,
        json!({
            "type": "VisionEngine", "websiteURL": page, "module": "slider_1",
            "image": IMAGE, "imageBackground": BACKGROUND,
        })
    );
    assert_eq!(
        tasks[2].task,
        json!({ "type": "ImageToTextTask", "websiteURL": page, "body": IMAGE, "module": "common" })
    );
    assert!(tasks.iter().all(|task| task.client_key_sent));
    let models: Vec<String> = usage
        .events()
        .iter()
        .map(|event| event.model.clone())
        .collect();
    assert_eq!(
        models,
        [
            "capsolver-recaptcha-classification",
            "capsolver-vision-engine",
            "capsolver-image-to-text",
        ]
    );
    let finals = usage.tracked.finals.lock().unwrap();
    assert_eq!(finals.len(), 3);
    assert!(
        finals
            .iter()
            .all(|evidence| evidence.provider_request_id.is_some())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_single_tile_answer_and_a_polled_rotation_are_read(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        scripted(
            Outcome::Ready,
            Some(json!({ "type": "single", "hasObject": true, "size": 1 })),
        ),
    );
    emulator.set_recognition(
        RecognitionType::VisionEngine,
        scripted(
            Outcome::ProcessingThenReady { polls: 2 },
            Some(json!({ "angle": 47 })),
        ),
    );
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let mut rotate = slider(2);
    rotate["module"] = json!("rotate_1");

    let (_, single) = answer(&app, recognize_request("mak_agent", &run, tiles(1))).await;
    let (_, rotated) = answer(&app, recognize_request("mak_agent", &run, rotate)).await;

    assert_eq!(
        single["answer"],
        json!({ "kind": "recaptchaTiles", "tiles": [0] })
    );
    assert_eq!(
        rotated["answer"],
        json!({ "kind": "vision", "angle": 47.0 })
    );
    let rotate_task = emulator.created_tasks()[1].task_id.clone().unwrap();
    assert_eq!(emulator.polls(&rotate_task), Some(3));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn unread_images_and_vendor_errors_are_reported_and_only_answers_are_billed(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    emulator.set_recognition(
        RecognitionType::ImageToText,
        scripted(Outcome::Unsolvable, None),
    );
    emulator.set_recognition(
        RecognitionType::VisionEngine,
        scripted(Outcome::ZeroBalance, None),
    );
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        scripted(Outcome::RateLimited, None),
    );
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let (status, unread) = answer(&app, recognize_request("mak_agent", &run, text(1))).await;
    let (_, broke) = answer(&app, recognize_request("mak_agent", &run, slider(2))).await;
    let (_, limited) = answer(&app, recognize_request("mak_agent", &run, tiles(3))).await;
    // A tile off a 3x3 grid is the vendor breaking its contract.
    emulator.set_recognition(
        RecognitionType::RecaptchaClassification,
        scripted(
            Outcome::Ready,
            Some(json!({ "type": "multi", "objects": [1, 9] })),
        ),
    );
    let (_, off_grid) = answer(&app, recognize_request("mak_agent", &run, tiles(4))).await;
    // A module's reading the contract has no field for is no reading.
    emulator.set_recognition(
        RecognitionType::VisionEngine,
        scripted(Outcome::Ready, Some(json!({ "points": [[123, 88]] }))),
    );
    let (_, no_reading) = answer(&app, recognize_request("mak_agent", &run, slider(5))).await;
    emulator.set_recognition(
        RecognitionType::VisionEngine,
        scripted(Outcome::Ready, Some(json!({ "box": [1, 2, 3] }))),
    );
    let (_, short_box) = answer(&app, recognize_request("mak_agent", &run, slider(6))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(unread, json!({ "outcome": "unrecognized" }));
    assert_eq!(
        broke,
        json!({ "outcome": "vendorError", "kind": "outOfBalance" })
    );
    assert_eq!(
        limited,
        json!({ "outcome": "vendorError", "kind": "rateLimited" })
    );
    assert_eq!(
        off_grid,
        json!({ "outcome": "vendorError", "kind": "unavailable" })
    );
    assert_eq!(no_reading, json!({ "outcome": "unrecognized" }));
    assert_eq!(
        short_box,
        json!({ "outcome": "vendorError", "kind": "unavailable" })
    );
    // CapSolver charged the three it answered, usable or not.
    let models: Vec<String> = usage
        .events()
        .iter()
        .map(|event| event.model.clone())
        .collect();
    assert_eq!(
        models,
        [
            "capsolver-recaptcha-classification",
            "capsolver-vision-engine",
            "capsolver-vision-engine",
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_run_allows_six_recognitions_beside_its_solves(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let runs = Arc::new(PgSolverRuns::new(pool.clone(), RunLimits::default()));
    let app = router(CaptchaGateway::new(
        access(true),
        Capsolver::new("capsolver-key", &emulator.base_url()).unwrap(),
        Arc::new(NoPool),
        Arc::new(RecordingUsage::default()),
        Ledgers {
            runs: runs.clone(),
            solves: runs.clone(),
            recognitions: runs,
            run_limits: RunLimits::default(),
            solve_limits: FAST,
            tasks: tokio_util::task::TaskTracker::new(),
        },
    ));
    let run = start_run(&app, "mak_agent").await;

    let mut answers = Vec::new();
    for recognize_id in 1..=7_u128 {
        answers.push(
            answer(
                &app,
                recognize_request("mak_agent", &run, text(recognize_id)),
            )
            .await,
        );
    }
    let (_, solved) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
            }),
        ),
    )
    .await;

    for (status, answered) in &answers[..6] {
        assert_eq!(*status, StatusCode::OK);
        assert_eq!(answered["outcome"], "recognized");
    }
    assert_eq!(answers[6].0, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(answers[6].1["code"], "solver_run_exhausted");
    assert_eq!(solved["outcome"], "solved");
    assert_eq!(emulator.created_tasks().len(), 7);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_repeated_recognize_id_on_another_replica_replays_its_answer(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, usage) = gateway_on(&pool, &emulator, FAST);
    let (replica, replica_usage) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let other_run = start_run(&replica, "mak_other").await;

    let (_, first) = answer(&app, recognize_request("mak_agent", &run, tiles(1))).await;
    let (_, repeated) = answer(&replica, recognize_request("mak_agent", &run, tiles(1))).await;
    let (status, taken) = answer(
        &replica,
        recognize_request("mak_other", &other_run, tiles(1)),
    )
    .await;
    // Bound to its run: the agent's next run gets no replay of it.
    answer(&app, end_request("mak_agent", &run, "{}")).await;
    let next_run = start_run(&app, "mak_agent").await;
    let (next_status, next) =
        answer(&app, recognize_request("mak_agent", &next_run, tiles(1))).await;

    assert_eq!(first["outcome"], "recognized");
    assert_eq!(repeated, first);
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        taken,
        json!({ "error": "this recognizeId belongs to another agent or run", "code": "recognize_id_taken" })
    );
    assert_eq!(next_status, StatusCode::CONFLICT);
    assert_eq!(next["code"], "recognize_id_taken");
    assert_eq!(emulator.created_tasks().len(), 1);
    assert_eq!(usage.events().len(), 1);
    assert!(replica_usage.events().is_empty());
    let used = sqlx::query_scalar!(
        "SELECT recognitions_used FROM agent_captcha_runs WHERE id = $1",
        Uuid::parse_str(&run).unwrap()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(used, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recognition_needs_a_live_run_of_its_own(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let other_run = start_run(&app, "mak_other").await;
    let mut without_run = recognize_request("mak_agent", &run, text(1));
    without_run.headers_mut().remove("x-macro-solver-run");

    let (missing, missing_body) = answer(&app, without_run).await;
    let (theirs, theirs_body) =
        answer(&app, recognize_request("mak_agent", &other_run, text(1))).await;
    let (ended_status, _) = answer(&app, end_request("mak_agent", &run, "{}")).await;
    let (ended, ended_body) = answer(&app, recognize_request("mak_agent", &run, text(1))).await;
    sqlx::query!("UPDATE agent_captcha_runs SET expires_at = now() - interval '1 second'")
        .execute(&pool)
        .await
        .unwrap();
    let (expired, expired_body) =
        answer(&app, recognize_request("mak_other", &other_run, text(2))).await;

    assert_eq!(missing, StatusCode::FORBIDDEN);
    assert_eq!(missing_body["code"], "solver_run_required");
    assert_eq!(theirs, StatusCode::FORBIDDEN);
    assert_eq!(theirs_body["code"], "solver_run_required");
    assert_eq!(ended_status, StatusCode::OK);
    assert_eq!(ended, StatusCode::FORBIDDEN);
    assert_eq!(ended_body["code"], "solver_run_ended");
    assert_eq!(expired, StatusCode::FORBIDDEN);
    assert_eq!(expired_body["code"], "solver_run_expired");
    assert!(emulator.created_tasks().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_recognize_takes_a_body_of_megabytes(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    // About 1.1 MB of image once decoded.
    let image = "A".repeat(1_500_000);
    let mut large = text(1);
    large["image"] = json!(image);
    let mut too_large = text(2);
    too_large["image"] = json!("A".repeat(2_200_000));

    let (status, recognized) = answer(&app, recognize_request("mak_agent", &run, large)).await;
    let (too_large_status, _) = answer(&app, recognize_request("mak_agent", &run, too_large)).await;
    let (solve_status, _) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": SOLVE,
                "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": image },
            }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(recognized["outcome"], "recognized");
    assert_eq!(
        emulator.created_tasks()[0].task["body"],
        "<1500000 base64 chars>"
    );
    assert_eq!(too_large_status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(solve_status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(emulator.created_tasks().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn bad_recognitions_never_reach_the_vendor(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let mut data_url = text(1);
    data_url["image"] = json!(format!("data:image/png;base64,{IMAGE}"));
    let mut five_by_five = tiles(1);
    five_by_five["grid"] = json!("5x5");
    let mut no_question = tiles(1);
    no_question["question"] = json!(" ");
    let mut odd_module = slider(1);
    odd_module["module"] = json!("slider 1; drop");
    let mut not_http = text(1);
    not_http["pageUrl"] = json!("javascript:alert(1)");
    let mut not_base64 = slider(1);
    not_base64["imageBackground"] = json!("not base64!");

    let mut refused = Vec::new();
    for body in [
        data_url,
        five_by_five,
        no_question,
        odd_module,
        not_http,
        not_base64,
    ] {
        refused.push(answer(&app, recognize_request("mak_agent", &run, body)).await);
    }

    for (status, body) in &refused {
        assert_eq!(*status, StatusCode::BAD_REQUEST, "{body}");
    }
    assert_eq!(
        refused[0].1,
        json!({ "error": "image and imageBackground must be non-empty base64, without a data: prefix" })
    );
    assert!(emulator.created_tasks().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_second_recognition_while_one_runs_is_refused_and_not_remembered(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let entered = Arc::new(tokio::sync::Notify::new());
    let gate = Arc::new(tokio::sync::Notify::new());
    let (app, usage) = gateway_with(
        &pool,
        GatedSolver {
            entered: entered.clone(),
            gate: gate.clone(),
        },
        FAST,
    );
    let run = start_run(&app, "mak_agent").await;

    let running = tokio::spawn({
        let app = app.clone();
        let run = run.clone();
        async move { answer(&app, recognize_request("mak_agent", &run, text(1))).await }
    });
    entered.notified().await;
    let (_, refused) = answer(&app, recognize_request("mak_agent", &run, text(2))).await;
    let (joined_status, joined) = answer(&app, recognize_request("mak_agent", &run, text(1))).await;
    gate.notify_one();
    let (_, recognized) = running.await.unwrap();
    gate.notify_one();
    let (_, retried) = answer(&app, recognize_request("mak_agent", &run, text(2))).await;

    assert_eq!(
        refused,
        json!({ "outcome": "budgetExceeded", "limit": "concurrent" })
    );
    assert_eq!(joined_status, StatusCode::CONFLICT);
    assert_eq!(joined["code"], "recognize_in_progress");
    assert_eq!(
        recognized,
        json!({
            "outcome": "recognized",
            "taskId": "task-1",
            "answer": { "kind": "imageToText", "text": "read" },
        })
    );
    assert_eq!(retried["outcome"], "recognized");
    assert_eq!(usage.events().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn telemetry_records_a_recognitions_kind_and_size_but_never_its_image_or_question(
    pool: PgPool,
) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    tracing::callsite::rebuild_interest_cache();

    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;
    let mut asked = tiles(1);
    asked["question"] = json!("Select all images with secret-question");
    answer(&app, recognize_request("mak_agent", &run, asked)).await;

    let task_id = emulator.created_tasks()[0].task_id.clone().unwrap();
    let recorded = recorded.0.lock().unwrap().join("\n");
    for expected in [
        "captcha.kind=recaptchaTiles".to_owned(),
        "captcha.outcome=recognized".to_owned(),
        "captcha.host=shop.example.com".to_owned(),
        "captcha.image_bytes=5".to_owned(),
        format!("captcha.run_id={run}"),
        format!("captcha.task_id={task_id}"),
    ] {
        assert!(recorded.contains(&expected), "{expected} not in {recorded}");
    }
    for secret in [
        IMAGE,
        "secret-question",
        "secret-query",
        "signup",
        "capsolver-key",
    ] {
        assert!(!recorded.contains(secret), "{secret} in {recorded}");
    }
}

#[tokio::test]
async fn a_payer_out_of_credits_is_refused_with_the_code() {
    let response = brain_refused(
        &tracing::Span::none(),
        BrainRefusal::OutOfAiCredits(ai_billing_core::DenyReason::AllowanceExhausted),
    );
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert_eq!(response.headers()["x-macro-refusal"], "out_of_ai_credits");
    let body: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(
        body["error"]
            .as_str()
            .unwrap()
            .starts_with("out_of_ai_credits: "),
        "{body}"
    );
    assert_eq!(body["code"], "out_of_ai_credits");
}

/// The browser's user agent the teammate sends.
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) Chrome/131.0 Agent";

/// Agent exits over a pool in which [`AGENT`] leases a proxy when
/// `leasing`, and browses directly otherwise.
fn exits(leasing: bool) -> Arc<dyn solves::AgentExits> {
    Arc::new(PoolExits(if leasing {
        agent_exits::test::Leases::of(AGENT)
    } else {
        Arc::new(agent_exits::test::Leases(Some(Default::default())))
    }))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_leasing_agent_solves_enterprise_through_its_own_exit(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let solver = Capsolver::new("capsolver-key", &emulator.base_url()).unwrap();
    let (app, usage) = gateway_exiting(&pool, solver, exits(true), FAST);
    let run = start_run(&app, "mak_agent").await;

    let mut outcomes = Vec::new();
    for (solve, challenge) in [
        (
            1_u128,
            json!({ "kind": "recaptchaV2", "pageUrl": "https://signup.example.com/join?ref=secret-query",
                    "siteKey": "v2e-key", "enterprise": true, "dataS": "s-value" }),
        ),
        (
            2,
            json!({ "kind": "recaptchaV3", "pageUrl": "https://signup.example.com/join",
                    "siteKey": "v3e-key", "action": "signup", "enterprise": true }),
        ),
        (
            3,
            json!({ "kind": "recaptchaV2", "pageUrl": "https://signup.example.com/join", "siteKey": "v2-key" }),
        ),
    ] {
        let (_, outcome) = answer(
            &app,
            solve_request(
                "mak_agent",
                &run,
                json!({
                    "solveId": Uuid::from_u128(solve),
                    "challenge": challenge,
                    "userAgent": BROWSER_USER_AGENT,
                }),
            ),
        )
        .await;
        outcomes.push(outcome);
    }

    for outcome in &outcomes {
        assert_eq!(outcome["outcome"], "solved", "{outcome}");
    }
    let login = "pool-user";
    let tasks = emulator.created_tasks();
    assert_eq!(
        tasks[0].task,
        json!({
            "type": "ReCaptchaV2EnterpriseTask",
            "websiteURL": "https://signup.example.com/join",
            "websiteKey": "v2e-key",
            "enterprisePayload": { "s": "s-value" },
            "proxyType": "http",
            "proxyAddress": "gate.example",
            "proxyPort": 8000,
            "proxyLogin": login,
            "userAgent": BROWSER_USER_AGENT,
        })
    );
    assert_eq!(
        tasks[1].task,
        json!({
            "type": "ReCaptchaV3EnterpriseTask",
            "websiteURL": "https://signup.example.com/join",
            "websiteKey": "v3e-key",
            "pageAction": "signup",
            "proxyType": "http",
            "proxyAddress": "gate.example",
            "proxyPort": 8000,
            "proxyLogin": login,
            "userAgent": BROWSER_USER_AGENT,
        })
    );
    assert!(tasks[0].proxy_password_sent && tasks[1].proxy_password_sent);
    // Not Enterprise: its score doesn't depend on the exit, so the pool's
    // credentials don't go with it.
    assert_eq!(
        tasks[2].task,
        json!({
            "type": "ReCaptchaV2TaskProxyLess",
            "websiteURL": "https://signup.example.com/join",
            "websiteKey": "v2-key",
        })
    );
    assert!(!tasks[2].proxy_password_sent);
    // Nothing the agent is answered carries the pool.
    let answered = serde_json::to_string(&outcomes).unwrap();
    assert!(
        !answered.contains(agent_exits::test::POOL_PASSWORD),
        "{answered}"
    );
    assert!(!answered.contains(login), "{answered}");
    let models: Vec<String> = usage
        .events()
        .iter()
        .map(|event| event.model.clone())
        .collect();
    assert_eq!(
        models,
        [
            "capsolver-recaptcha-v2-enterprise",
            "capsolver-recaptcha-v3-enterprise",
            "capsolver-recaptcha-v2",
        ]
    );
}

/// One Enterprise v3 solve by [`AGENT`] through `exits`; the task it
/// created.
async fn one_enterprise_solve(
    pool: &PgPool,
    exits: Arc<dyn solves::AgentExits>,
) -> (StatusCode, Value, Option<capsolver_emulator::CreatedTask>) {
    let emulator = CapsolverEmulator::start().await.unwrap();
    let solver = Capsolver::new("capsolver-key", &emulator.base_url()).unwrap();
    let (app, _) = gateway_exiting(pool, solver, exits, FAST);
    let run = start_run(&app, "mak_agent").await;
    let (status, outcome) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                // Each its own solve: a repeated id would replay the last one.
                "solveId": Uuid::new_v4(),
                "challenge": { "kind": "recaptchaV3", "pageUrl": "https://signup.example.com/",
                               "siteKey": "v3e-key", "enterprise": true },
                "userAgent": BROWSER_USER_AGENT,
            }),
        ),
    )
    .await;
    // Ended, so the agent's next run may start: one is live per agent.
    answer(&app, end_request("mak_agent", &run, "{}")).await;
    (status, outcome, emulator.created_tasks().into_iter().next())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_browsing_directly_solves_enterprise_proxyless(pool: PgPool) {
    let _callsites = agents(&pool).await;

    let (_, outcome, task) = one_enterprise_solve(&pool, exits(false)).await;

    assert_eq!(outcome["outcome"], "solved");
    let task = task.unwrap();
    assert_eq!(
        task.task,
        json!({
            "type": "ReCaptchaV3EnterpriseTaskProxyLess",
            "websiteURL": "https://signup.example.com/",
            "websiteKey": "v3e-key",
        })
    );
    assert!(!task.proxy_password_sent);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_a_pool_every_agent_solves_proxyless(pool: PgPool) {
    let _callsites = agents(&pool).await;

    let (_, outcome, task) = one_enterprise_solve(&pool, Arc::new(NoPool)).await;

    assert_eq!(outcome["outcome"], "solved");
    let task = task.unwrap();
    assert_eq!(task.task["type"], "ReCaptchaV3EnterpriseTaskProxyLess");
    assert!(task.task.get("proxyLogin").is_none());
    assert!(task.task.get("userAgent").is_none());
    assert!(!task.proxy_password_sent);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unreadable_browser_network_is_a_503_and_no_task(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let unreadable: Arc<dyn solves::AgentExits> =
        Arc::new(PoolExits(Arc::new(agent_exits::test::Leases(None))));

    let (status, outcome, task) = one_enterprise_solve(&pool, unreadable).await;

    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(outcome["code"], "unavailable");
    assert!(task.is_none());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_user_agent_past_its_bound_is_refused(pool: PgPool) {
    let _callsites = agents(&pool).await;
    let emulator = CapsolverEmulator::start().await.unwrap();
    let (app, _) = gateway_on(&pool, &emulator, FAST);
    let run = start_run(&app, "mak_agent").await;

    let (status, _) = answer(
        &app,
        solve_request(
            "mak_agent",
            &run,
            json!({
                "solveId": Uuid::from_u128(1),
                "challenge": { "kind": "turnstile", "pageUrl": "https://example.com/", "siteKey": "key" },
                "userAgent": "M".repeat(MAX_USER_AGENT_CHARS + 1),
            }),
        ),
    )
    .await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(emulator.created_tasks().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn spans_say_how_an_enterprise_solve_went_out_but_never_the_pool(pool: PgPool) {
    let _callsites = GATEWAY_CALLSITES.write().await;
    insert_agents(&pool).await;
    use tracing_subscriber::layer::SubscriberExt;

    let recorded = Recorded::default();
    let _default =
        tracing::subscriber::set_default(tracing_subscriber::registry().with(recorded.clone()));
    tracing::callsite::rebuild_interest_cache();

    let (_, through_exit, _) = one_enterprise_solve(&pool, exits(true)).await;
    let through_exit_spans = std::mem::take(&mut *recorded.0.lock().unwrap()).join("\n");
    let (_, proxyless, _) = one_enterprise_solve(&pool, exits(false)).await;
    let proxyless_spans = recorded.0.lock().unwrap().join("\n");

    assert_eq!(through_exit["outcome"], "solved");
    assert_eq!(proxyless["outcome"], "solved");
    for expected in [
        "captcha.proxy=agent_exit",
        "captcha.kind=ReCaptchaV3EnterpriseTask",
    ] {
        assert!(
            through_exit_spans.contains(expected),
            "{expected} not in {through_exit_spans}"
        );
    }
    assert!(
        !through_exit_spans.contains("captcha.score_risk"),
        "{through_exit_spans}"
    );
    for expected in ["captcha.proxy=none", "captcha.score_risk=proxyless"] {
        assert!(
            proxyless_spans.contains(expected),
            "{expected} not in {proxyless_spans}"
        );
    }
    for secret in [
        agent_exits::test::POOL_PASSWORD,
        "pool-user",
        "gate.example",
        BROWSER_USER_AGENT,
        "capsolver-key",
    ] {
        assert!(
            !through_exit_spans.contains(secret),
            "{secret} in {through_exit_spans}"
        );
    }
}

#[test]
fn a_task_through_an_exit_never_shows_its_credentials_in_debug() {
    let upstream = agent_exits::test::upstream();
    let task = CaptchaTask::new(Challenge::RecaptchaV3 {
        page_url: "https://signup.example.com/".to_owned(),
        site_key: "v3e-key".to_owned(),
        action: None,
        enterprise: true,
    })
    .unwrap()
    .through(solves::AgentExit {
        upstream,
        user_agent: Some(BROWSER_USER_AGENT.to_owned()),
    });

    let debug = format!("{task:?}");

    assert!(
        debug.contains("ReCaptchaV3EnterpriseThroughExit"),
        "{debug}"
    );
    for secret in [agent_exits::test::POOL_PASSWORD, "pool-user"] {
        assert!(!debug.contains(secret), "{secret} in {debug}");
    }
}

#[test]
fn only_an_enterprise_challenge_goes_through_an_exit() {
    let exit = solves::AgentExit {
        upstream: agent_exits::test::upstream(),
        user_agent: None,
    };
    let turnstile = CaptchaTask::new(Challenge::Turnstile {
        page_url: "https://example.com/".to_owned(),
        site_key: "key".to_owned(),
        action: None,
        cdata: None,
    })
    .unwrap();

    let through = turnstile.clone().through(exit);

    assert_eq!(through, turnstile);
    assert!(through.exit.is_none());
}
