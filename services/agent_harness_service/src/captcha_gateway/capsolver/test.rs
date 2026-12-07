//! The adapter against servers that misbehave, and against the real
//! CapSolver. The live test is ignored: it spends real credits, and needs
//! `CAPSOLVER_API_KEY` in the process environment:
//!
//! ```sh
//! CAPSOLVER_API_KEY=... cargo test -p agent_harness_service \
//!   capsolver_live_contract -- --ignored --nocapture
//! ```

use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{StatusCode, header};
use axum::response::IntoResponse;
use axum::routing::post;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::json;
use uuid::Uuid;
use {ai_usage_core::UsageEvent, ai_usage_core::UsageRecorder};

use super::{Capsolver, MAX_RESPONSE_BYTES};
use crate::anthropic_gateway::brain::BrainCaller;
use crate::captcha_gateway::agent_exits::{self, NoPool};
use crate::captcha_gateway::recognitions::{
    ReadAnswer, Recognition, RecognitionAnswer, RecognitionTask, TileGrid,
};
use crate::captcha_gateway::solves::{
    AgentExit, CaptchaSolver, CaptchaTask, CaptchaToken, Challenge, Created, KeyBlock,
    MAX_POLLS_PER_TASK, Polled, Solution, SolveLimits, SolveOutcome, SolverError, Solves, TaskId,
    VendorErrorKind,
};
use crate::captcha_gateway::test::GATEWAY_CALLSITES;
use crate::config::CapsolverApiKey;
use crate::solver_runs::{Claimed, LedgerError, SolveClaim, SolveLedger, SolverRunId};

/// Google's and Cloudflare's published always-pass test site keys, on a page
/// that doesn't exist: the vendor needs no real page for them.
const TURNSTILE_TEST_KEY: &str = "1x00000000000000000000AA";
const RECAPTCHA_V2_TEST_KEY: &str = "6LeIxAcTAAAAAJcZVRqyHh71UMIEGNQ_MXjiZKhI";
const FIXTURE_PAGE: &str = "http://127.0.0.1/captcha-fixture";

struct NoUsage;

impl UsageRecorder for NoUsage {
    fn record(&self, _event: UsageEvent) {}
}

/// Admits every solve and keeps nothing: the contract is the vendor's.
struct EverySolve;

#[async_trait::async_trait]
impl SolveLedger for EverySolve {
    async fn claim(&self, _: &SolveClaim) -> Result<Claimed, LedgerError> {
        Ok(Claimed::New)
    }

    async fn finish(&self, _: Uuid, _: &SolveOutcome, _: Option<&str>) -> Result<(), LedgerError> {
        Ok(())
    }
}

/// A CapSolver origin serving `app`, and a client for it.
async fn capsolver_serving(app: Router) -> Capsolver {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base_url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Capsolver::new("capsolver-key", &base_url).unwrap()
}

fn recaptcha_task() -> CaptchaTask {
    CaptchaTask::new(Challenge::RecaptchaV2 {
        page_url: "https://example.com/login".to_owned(),
        site_key: "site".to_owned(),
        invisible: false,
        enterprise: false,
        data_s: None,
        action: None,
    })
    .unwrap()
}

fn created_task() -> serde_json::Value {
    json!({ "errorId": 0, "status": "idle", "taskId": "task-1" })
}

#[tokio::test]
async fn a_redirect_is_not_followed_with_the_key() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let followed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let app = Router::new()
        .route(
            "/createTask",
            post(|| async {
                (
                    StatusCode::TEMPORARY_REDIRECT,
                    [(header::LOCATION, "/elsewhere")],
                )
            }),
        )
        .route(
            "/elsewhere",
            post({
                let followed = followed.clone();
                move || async move {
                    followed.store(true, std::sync::atomic::Ordering::SeqCst);
                    axum::Json(created_task())
                }
            }),
        );
    let capsolver = capsolver_serving(app).await;

    let created = capsolver.create_task(&recaptcha_task()).await;

    assert_eq!(created.unwrap_err(), SolverError::Unreachable);
    assert!(
        !followed.load(std::sync::atomic::Ordering::SeqCst),
        "the body with clientKey was resent to the redirect target"
    );
}

#[tokio::test]
async fn a_failed_status_with_a_success_body_is_unreachable() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let app = Router::new().route(
        "/createTask",
        post(|| async { (StatusCode::BAD_GATEWAY, axum::Json(created_task())) }),
    );
    let capsolver = capsolver_serving(app).await;

    let created = capsolver.create_task(&recaptcha_task()).await;

    assert_eq!(created.unwrap_err(), SolverError::Unreachable);
}

#[tokio::test]
async fn a_vendor_error_on_a_failed_status_keeps_its_code() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let app = Router::new().route(
        "/createTask",
        post(|| async {
            (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({ "errorId": 1, "errorCode": "ERROR_ZERO_BALANCE" })),
            )
        }),
    );
    let capsolver = capsolver_serving(app).await;

    let created = capsolver.create_task(&recaptcha_task()).await;

    assert_eq!(
        created.unwrap_err(),
        SolverError::Vendor(VendorErrorKind::OutOfBalance)
    );
}

#[tokio::test]
async fn an_endless_response_is_cut_off_at_the_limit() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let app = Router::new().route(
        "/createTask",
        post(|| async {
            let chunk = axum::body::Bytes::from(vec![b' '; 16 * 1024]);
            let endless = futures::stream::repeat_with(move || {
                Ok::<_, std::convert::Infallible>(chunk.clone())
            });
            Body::from_stream(endless).into_response()
        }),
    );
    let capsolver = capsolver_serving(app).await;

    // Reading it all would never finish; the limit stops it at once.
    let created = tokio::time::timeout(
        Duration::from_secs(5),
        capsolver.create_task(&recaptcha_task()),
    )
    .await
    .expect("the response was read past the limit");

    assert_eq!(created.unwrap_err(), SolverError::Unreachable);
}

#[tokio::test]
async fn a_response_at_the_limit_is_read() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let mut body = serde_json::to_vec(&created_task()).unwrap();
    body.resize(MAX_RESPONSE_BYTES, b' ');
    let app = Router::new().route("/createTask", post(move || async move { body }));
    let capsolver = capsolver_serving(app).await;

    let created = capsolver.create_task(&recaptcha_task()).await.unwrap();

    assert!(matches!(created, Created::Pending(_)), "{created:?}");
}

/// Records when each `getTaskResult` was asked, and answers `ready` on the
/// third.
#[derive(Default)]
struct ClockedSolver {
    polled_at: std::sync::Mutex<Vec<tokio::time::Instant>>,
}

impl CaptchaSolver for ClockedSolver {
    async fn create_task(&self, _: &CaptchaTask) -> Result<Created, SolverError> {
        Ok(Created::Pending(TaskId::new("task-1".to_owned())))
    }

    async fn task_result(&self, _: &TaskId) -> Result<Polled, SolverError> {
        let mut polled_at = self.polled_at.lock().unwrap();
        polled_at.push(tokio::time::Instant::now());
        if polled_at.len() < 3 {
            return Ok(Polled::Pending);
        }
        Ok(Polled::Ready(Solution {
            token: CaptchaToken::new("token".to_owned()),
            user_agent: None,
        }))
    }

    async fn create_recognition(
        &self,
        _: &RecognitionTask,
    ) -> Result<Created<ReadAnswer>, SolverError> {
        unreachable!("only a solve is polled here")
    }

    async fn recognition_result(
        &self,
        _: &RecognitionTask,
        _: &TaskId,
    ) -> Result<Polled<ReadAnswer>, SolverError> {
        unreachable!("only a solve is polled here")
    }
}

#[tokio::test(start_paused = true)]
async fn a_pending_task_is_polled_every_second() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let solver = Arc::new(ClockedSolver::default());
    let solves = Solves::new(
        solver.clone(),
        Arc::new(NoPool),
        Arc::new(EverySolve),
        Arc::new(NoUsage),
        SolveLimits::default(),
        KeyBlock::default(),
        tokio_util::task::TaskTracker::new(),
    );
    let agent = BrainCaller {
        user_id: MacroUserIdStr::parse_from_str("macro|clocked@agents.macro.invalid")
            .unwrap()
            .into_owned(),
        team_id: Uuid::now_v7(),
        payer: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
    };
    let started = tokio::time::Instant::now();

    let outcome = solves
        .solve(
            &agent,
            SolverRunId(Uuid::now_v7()),
            Uuid::now_v7(),
            recaptcha_task(),
            &tracing::Span::none(),
        )
        .await
        .unwrap();

    assert!(
        matches!(outcome, SolveOutcome::Solved { .. }),
        "{outcome:?}"
    );
    let since_start: Vec<Duration> = solver
        .polled_at
        .lock()
        .unwrap()
        .iter()
        .map(|at| *at - started)
        .collect();
    assert_eq!(
        since_start,
        [1, 2, 3].map(Duration::from_secs),
        "polled at {since_start:?}"
    );
}

/// Answers each `createTask` with `through_exit` when the task carries the
/// agent's exit and a pending task otherwise, then each poll with the next
/// of `polls`; keeps the type of every task sent.
struct ScriptedSolver {
    through_exit: Option<SolverError>,
    polls: std::sync::Mutex<std::collections::VecDeque<Result<Polled, SolverError>>>,
    sent: std::sync::Mutex<Vec<&'static str>>,
}

impl ScriptedSolver {
    fn new(
        through_exit: Option<SolverError>,
        polls: impl IntoIterator<Item = Result<Polled, SolverError>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            through_exit,
            polls: std::sync::Mutex::new(polls.into_iter().collect()),
            sent: std::sync::Mutex::default(),
        })
    }

    fn polls_left(&self) -> usize {
        self.polls.lock().unwrap().len()
    }
}

impl CaptchaSolver for ScriptedSolver {
    async fn create_task(&self, task: &CaptchaTask) -> Result<Created, SolverError> {
        self.sent.lock().unwrap().push(task.task_type.into());
        match (&task.exit, &self.through_exit) {
            (Some(_), Some(error)) => Err(*error),
            _ => Ok(Created::Pending(TaskId::new("task-1".to_owned()))),
        }
    }

    async fn task_result(&self, _: &TaskId) -> Result<Polled, SolverError> {
        self.polls
            .lock()
            .unwrap()
            .pop_front()
            .expect("polled past the script")
    }

    async fn create_recognition(
        &self,
        _: &RecognitionTask,
    ) -> Result<Created<ReadAnswer>, SolverError> {
        unreachable!("only a solve is sent here")
    }

    async fn recognition_result(
        &self,
        _: &RecognitionTask,
        _: &TaskId,
    ) -> Result<Polled<ReadAnswer>, SolverError> {
        unreachable!("only a solve is sent here")
    }
}

fn ready() -> Result<Polled, SolverError> {
    Ok(Polled::Ready(Solution {
        token: CaptchaToken::new("token".to_owned()),
        user_agent: None,
    }))
}

/// An Enterprise reCAPTCHA v2 task placed on the agent's exit.
fn through_exit_task() -> CaptchaTask {
    CaptchaTask::new(Challenge::RecaptchaV2 {
        page_url: "https://example.com/login".to_owned(),
        site_key: "site".to_owned(),
        invisible: false,
        enterprise: true,
        data_s: None,
        action: None,
    })
    .unwrap()
    .through(AgentExit {
        upstream: agent_exits::test::upstream(),
        user_agent: None,
    })
}

async fn solve_with(solver: Arc<ScriptedSolver>, task: CaptchaTask) -> SolveOutcome {
    let solves = Solves::new(
        solver,
        Arc::new(NoPool),
        Arc::new(EverySolve),
        Arc::new(NoUsage),
        SolveLimits::default(),
        KeyBlock::default(),
        tokio_util::task::TaskTracker::new(),
    );
    let agent = BrainCaller {
        user_id: MacroUserIdStr::parse_from_str("macro|scripted@agents.macro.invalid")
            .unwrap()
            .into_owned(),
        team_id: Uuid::now_v7(),
        payer: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
    };
    solves
        .solve(
            &agent,
            SolverRunId(Uuid::now_v7()),
            Uuid::now_v7(),
            task,
            &tracing::Span::none(),
        )
        .await
        .unwrap()
}

#[tokio::test(start_paused = true)]
async fn an_error_capsolver_answers_a_poll_with_ends_the_solve_at_once() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    // A code the adapter doesn't know, such as a proxy error, reads as
    // unavailable.
    let solver = ScriptedSolver::new(
        None,
        [
            Err(SolverError::Vendor(VendorErrorKind::Unavailable)),
            ready(),
        ],
    );
    let started = tokio::time::Instant::now();

    let outcome = solve_with(solver.clone(), recaptcha_task()).await;

    assert_eq!(
        outcome,
        SolveOutcome::VendorError {
            kind: VendorErrorKind::Unavailable
        }
    );
    assert_eq!(solver.polls_left(), 1);
    assert_eq!(started.elapsed(), Duration::from_secs(1));
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_or_an_unreachable_capsolver_is_waited_out() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let solver = ScriptedSolver::new(
        None,
        [
            Err(SolverError::Unreachable),
            Err(SolverError::Vendor(VendorErrorKind::RateLimited)),
            ready(),
        ],
    );

    let outcome = solve_with(solver.clone(), recaptcha_task()).await;

    assert!(
        matches!(outcome, SolveOutcome::Solved { .. }),
        "{outcome:?}"
    );
    assert_eq!(solver.polls_left(), 0);
}

#[tokio::test(start_paused = true)]
async fn a_task_capsolver_refuses_through_the_exit_is_sent_once_more_proxyless() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    for refusal in [
        SolverError::Vendor(VendorErrorKind::Unavailable),
        SolverError::Vendor(VendorErrorKind::InvalidTask),
        SolverError::Vendor(VendorErrorKind::Unsupported),
        SolverError::Unsolvable,
    ] {
        let solver = ScriptedSolver::new(Some(refusal), [ready()]);

        let outcome = solve_with(solver.clone(), through_exit_task()).await;

        assert!(
            matches!(outcome, SolveOutcome::Solved { .. }),
            "{refusal:?}: {outcome:?}"
        );
        assert_eq!(
            *solver.sent.lock().unwrap(),
            [
                "ReCaptchaV2EnterpriseTask",
                "ReCaptchaV2EnterpriseTaskProxyLess"
            ],
            "{refusal:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_failure_the_exit_cant_explain_is_not_sent_again() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    for kind in [
        VendorErrorKind::RateLimited,
        VendorErrorKind::OutOfBalance,
        VendorErrorKind::KeyBlocked,
    ] {
        let solver = ScriptedSolver::new(Some(SolverError::Vendor(kind)), []);

        let outcome = solve_with(solver.clone(), through_exit_task()).await;

        assert_eq!(outcome, SolveOutcome::VendorError { kind });
        assert_eq!(*solver.sent.lock().unwrap(), ["ReCaptchaV2EnterpriseTask"]);
    }
}

#[test]
fn only_a_code_shaped_like_capsolvers_is_recorded() {
    let longest = format!("ERROR_{}", "X".repeat(48));
    for (code, recorded) in [
        ("ERROR_PROXY_CONNECT_REFUSED", "ERROR_PROXY_CONNECT_REFUSED"),
        ("ERROR_SERVICE_UNAVALIABLE", "ERROR_SERVICE_UNAVALIABLE"),
        (longest.as_str(), longest.as_str()),
        (&format!("ERROR_{}", "X".repeat(49)), "other"),
        ("ERROR_", "other"),
        ("ERROR_proxy", "other"),
        ("ERROR_PROXY 1.2.3.4", "other"),
        ("PROXY_ERROR", "other"),
        ("", "other"),
    ] {
        assert_eq!(super::error_code_name(code), recorded, "{code:?}");
    }
}

#[test]
fn a_whole_wait_of_polls_stays_under_the_vendors_per_task_limit() {
    let limits = SolveLimits::default();
    assert_eq!(limits.poll_interval, Duration::from_secs(1));
    // A poll is due at each whole interval strictly before `max_wait`.
    let most_polls = (limits.max_wait.as_millis() - 1) / limits.poll_interval.as_millis();
    assert_eq!(most_polls, 119);
    assert!(most_polls <= u128::from(MAX_POLLS_PER_TASK));
}

#[tokio::test]
#[ignore = "calls the real CapSolver and spends credits; needs CAPSOLVER_API_KEY"]
async fn capsolver_live_contract() {
    let _callsites = GATEWAY_CALLSITES.read().await;
    let key = CapsolverApiKey::new().expect(
        "capsolver_live_contract needs CAPSOLVER_API_KEY set to a CapSolver key in the process \
         environment",
    );
    let key = key.as_ref().trim();
    assert!(!key.is_empty(), "CAPSOLVER_API_KEY is blank");
    let base_url = service_urls::CapsolverApiUrl::new().unwrap();
    let solves = Solves::new(
        Arc::new(Capsolver::new(key, base_url.as_str()).unwrap()),
        Arc::new(NoPool),
        Arc::new(EverySolve),
        Arc::new(NoUsage),
        SolveLimits::default(),
        KeyBlock::default(),
        tokio_util::task::TaskTracker::new(),
    );
    let agent = BrainCaller {
        user_id: MacroUserIdStr::parse_from_str("macro|live-contract@agents.macro.invalid")
            .unwrap()
            .into_owned(),
        team_id: Uuid::now_v7(),
        payer: MacroUserIdStr::parse_from_str("macro|owner@example.com")
            .unwrap()
            .into_owned(),
    };

    let challenges = [
        (
            "turnstile",
            Challenge::Turnstile {
                page_url: FIXTURE_PAGE.to_owned(),
                site_key: TURNSTILE_TEST_KEY.to_owned(),
                action: None,
                cdata: None,
            },
        ),
        (
            "recaptchaV2",
            Challenge::RecaptchaV2 {
                page_url: FIXTURE_PAGE.to_owned(),
                site_key: RECAPTCHA_V2_TEST_KEY.to_owned(),
                invisible: false,
                enterprise: false,
                data_s: None,
                action: None,
            },
        ),
    ];
    let mut outcomes = Vec::new();
    for (name, challenge) in challenges {
        let outcome = solves
            .solve(
                &agent,
                SolverRunId(Uuid::now_v7()),
                Uuid::now_v7(),
                CaptchaTask::new(challenge).unwrap(),
                &tracing::Span::none(),
            )
            .await
            .unwrap();
        // The token's Debug is redacted; a vendor error shows its kind.
        eprintln!("{name}: {outcome:?}");
        outcomes.push((name, outcome));
    }

    for (name, outcome) in outcomes {
        match outcome {
            SolveOutcome::Solved { token, .. } => {
                let token = serde_json::to_value(&token).unwrap();
                assert!(
                    token.as_str().is_some_and(|token| !token.is_empty()),
                    "{name} came back with no token"
                );
            }
            other => panic!("{name} was not solved: {other:?}"),
        }
    }
}

fn text_task() -> RecognitionTask {
    RecognitionTask::new(
        "https://example.com/signup".to_owned(),
        Recognition::ImageToText {
            image: "aW1hZ2U=".to_owned(),
            module: None,
        },
    )
    .unwrap()
}

fn tiles_task() -> RecognitionTask {
    RecognitionTask::new(
        "https://example.com/signup".to_owned(),
        Recognition::RecaptchaTiles {
            image: "aW1hZ2U=".to_owned(),
            question: "/m/0k4j".to_owned(),
            grid: TileGrid::FourByFour,
        },
    )
    .unwrap()
}

/// A CapSolver whose `createTask` answers `body`.
async fn creating(body: serde_json::Value) -> Capsolver {
    capsolver_serving(
        Router::new().route("/createTask", post(move || async move { axum::Json(body) })),
    )
    .await
}

#[tokio::test]
async fn a_single_image_without_the_object_reads_as_no_tiles() {
    let capsolver = creating(json!({
        "errorId": 0, "status": "ready", "taskId": "task-1",
        "solution": { "type": "single", "hasObject": false, "size": 1 },
    }))
    .await;

    let created = capsolver.create_recognition(&tiles_task()).await.unwrap();

    let Created::Ready(task_id, answer) = created else {
        panic!("{created:?}");
    };
    assert_eq!(task_id.as_str(), "task-1");
    assert_eq!(
        answer,
        Ok(RecognitionAnswer::RecaptchaTiles { tiles: Vec::new() })
    );
}

#[tokio::test]
async fn a_failed_or_unreadable_recognition_is_never_an_answer_but_keeps_its_task() {
    let failed = creating(json!({ "errorId": 0, "status": "failed", "taskId": "task-1" })).await;
    let neither = creating(json!({
        "errorId": 0, "status": "ready", "taskId": "task-1", "solution": { "type": "multi" },
    }))
    .await;
    let no_task_id = creating(json!({
        "errorId": 0, "status": "ready", "solution": { "text": "abc" },
    }))
    .await;

    assert_eq!(
        failed.create_recognition(&text_task()).await.unwrap_err(),
        SolverError::Unsolvable
    );
    // Answered, so charged: the task stays, its answer can't be read.
    let Created::Ready(task_id, unreadable) =
        neither.create_recognition(&tiles_task()).await.unwrap()
    else {
        panic!("an answered task is ready");
    };
    assert_eq!(task_id.as_str(), "task-1");
    assert_eq!(
        unreadable,
        Err(SolverError::Vendor(VendorErrorKind::Unavailable))
    );
    assert_eq!(
        no_task_id
            .create_recognition(&text_task())
            .await
            .unwrap_err(),
        SolverError::Vendor(VendorErrorKind::Unavailable)
    );
}
