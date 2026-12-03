//! A dev server for benchmarking an agent teammate's brain routes without
//! the rest of the harness: `/brain/captcha/runs`, `/brain/captcha/solve` and
//! `/brain/fireworks/v1/chat/completions`, and the teammate brain's
//! `/brain/openai/v1/responses` and `/brain/google/v1beta/models/*`, over
//! the real router constructors, the real CapSolver, Fireworks, OpenAI and
//! Gemini adapters and the Postgres solver-run store, behind a fixed bench
//! key.
//!
//! - `--database-url` (required): a migrated MacroDB holding the solver
//!   runs and solves; `--agent` must be a `"User"` row in it.
//! - `BRAIN_BENCH_KEY` (required): the one bearer key it accepts, mapped to
//!   `--agent` and a fixed team.
//! - `FIREWORK_API_KEY` (required): forwarded to Fireworks.
//! - `CAPSOLVER_API_KEY` (required); `OVERRIDE_CAPSOLVER_API_URL` points it
//!   at `capsolver_emulator`.
//! - `OPENAI_API_KEY` (optional): forwarded to OpenAI; unset leaves
//!   `/brain/openai` unmounted. The bench has no screens, so no notices.
//! - `GOOGLE_GENERATIVE_AI_API_KEY` (optional): Gemini 4 Hydrogen; unset
//!   leaves `/brain/google` unmounted. `GOOGLE_GEMINI_FRONTIER_API_KEY`
//!   (optional) adds Gemini 4 Neon, always on Google's own host.
//!   `OVERRIDE_GOOGLE_GENERATIVE_AI_API_URL` points Hydrogen at
//!   `model_emulator`.
//!
//! Every usage row is printed to stdout as one JSON line and served as a JSON
//! array at `GET /_bench/usage`. Never deployed: the binary needs the
//! `brain-bench` feature.

use std::{
    io::Write,
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use ai_billing_core::DisabledAiAdmissionService;
use {ai_usage_core::UsageAmount, ai_usage_core::UsageEvent, ai_usage_core::UsageRecorder};
use axum::{Json, Router, extract::State, routing::get};
use clap::Parser;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::anthropic_gateway::brain::{
    BrainAccess, BrainAuthenticator, BrainCaller, BrainLookup, BrainRollout,
};
use crate::config::{CapsolverApiKey, FireworkApiKey};
use crate::{captcha_gateway, fireworks_gateway, solver_runs};

/// The agent every bench call is billed to, unless `--agent` names another.
const BENCH_AGENT: &str = "macro|brain-bench@agents.macro.invalid";
const BENCH_TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0b0b);

macro_env_var::env_vars!(
    /// The bearer key the bench accepts.
    struct BrainBenchKey;
);

macro_env_var::maybe_env_vars!(
    /// Macro's OpenAI key; unset leaves `/brain/openai` unmounted.
    struct OpenaiApiKey;
    /// Macro's shared Gemini key; unset leaves `/brain/google` unmounted.
    struct GoogleGenerativeAiApiKey;
    /// The dedicated Gemini 4 key, for Gemini 4 Neon.
    struct GoogleGeminiFrontierApiKey;
);

#[derive(Parser)]
#[command(about = "Serve the brain CAPTCHA, Fireworks, OpenAI and Gemini routes for benchmarking")]
struct Args {
    /// Address to serve on.
    #[arg(long, default_value = "127.0.0.1:8490")]
    listen: SocketAddr,
    /// Postgres the solver runs and solves are kept in.
    #[arg(long)]
    database_url: String,
    /// The agent (`"User"` id) every call is made and billed as.
    #[arg(long, default_value = BENCH_AGENT)]
    agent: String,
}

/// Accepts exactly the bench key.
struct BenchAuthenticator {
    key: BrainBenchKey,
    agent: MacroUserIdStr<'static>,
}

impl BrainAuthenticator for BenchAuthenticator {
    fn authenticate<'a>(&'a self, key: &'a str) -> BrainLookup<'a> {
        let known = key == self.key.as_ref();
        Box::pin(async move {
            Ok(known.then(|| BrainCaller {
                user_id: self.agent.clone(),
                team_id: BENCH_TEAM,
                payer: self.agent.clone(),
            }))
        })
    }
}

/// Keeps every usage row in memory and prints it as a JSON line.
#[derive(Default)]
struct BenchUsage {
    rows: Mutex<Vec<Value>>,
}

impl UsageRecorder for BenchUsage {
    fn record(&self, event: UsageEvent) {
        let row = usage_row(&event);
        if let Ok(line) = serde_json::to_string(&row) {
            let mut stdout = std::io::stdout().lock();
            let _ = writeln!(stdout, "{line}");
        }
        self.rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(row);
    }
}

fn usage_row(event: &UsageEvent) -> Value {
    let amount = match event.amount {
        UsageAmount::Tokens {
            input,
            output,
            cache_read,
            cache_write,
        } => json!({
            "kind": "tokens",
            "input": input,
            "output": output,
            "cacheRead": cache_read,
            "cacheWrite": cache_write,
        }),
        UsageAmount::Audio { duration } => {
            json!({ "kind": "audio", "seconds": duration.as_secs_f64() })
        }
        UsageAmount::ProviderCredits { credits } => {
            json!({ "kind": "providerCredits", "credits": credits })
        }
    };
    json!({
        "feature": event.feature,
        "user": event.user.as_ref(),
        "model": event.model,
        "amount": amount,
    })
}

async fn usage(State(usage): State<Arc<BenchUsage>>) -> Json<Vec<Value>> {
    Json(
        usage
            .rows
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone(),
    )
}

/// Parses `--listen`, reads the keys and serves until the process stops.
/// Tracing is the caller's (`macro_entrypoint`).
pub fn run() -> impl std::future::Future<Output = anyhow::Result<()>> {
    serve()
}

async fn serve() -> anyhow::Result<()> {
    let args = Args::parse();
    let agent = MacroUserIdStr::parse_from_str(&args.agent)
        .map_err(|error| anyhow::anyhow!("--agent is not a Macro user id: {error:?}"))?
        .into_owned();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(4)
        .connect(&args.database_url)
        .await?;
    let access = BrainAccess {
        brains: Arc::new(BenchAuthenticator {
            key: BrainBenchKey::new()?,
            agent,
        }),
        rollout: BrainRollout::always_on(),
        admission: Arc::new(DisabledAiAdmissionService),
        // Admission is off here, so nothing is refused for credits.
        credit_pauses: Arc::new(NeverOutOfCredits),
    };
    let recorder = Arc::new(BenchUsage::default());

    let capsolver_key = CapsolverApiKey::new()?;
    let capsolver = captcha_gateway::Capsolver::new(
        capsolver_key.as_ref(),
        macro_service_urls::CapsolverApiUrl::new()?.as_str(),
    )?;
    let firework_key = FireworkApiKey::new()?;
    let run_limits = solver_runs::RunLimits::default();
    let runs = Arc::new(solver_runs::pg::PgSolverRuns::new(pool, run_limits));
    let captcha = captcha_gateway::CaptchaGateway::new(
        access.clone(),
        capsolver,
        // The bench solves proxyless, as a deployment without a pool does.
        Arc::new(captcha_gateway::NoPool),
        recorder.clone(),
        captcha_gateway::Ledgers {
            runs: runs.clone(),
            solves: runs.clone(),
            recognitions: runs.clone(),
            run_limits,
            solve_limits: captcha_gateway::SolveLimits::default(),
            tasks: tokio_util::task::TaskTracker::new(),
        },
    );
    let openai_key = OpenaiApiKey::new();
    let openai_key = openai_key
        .as_ref()
        .and_then(OpenaiApiKey::value)
        .map(str::trim)
        .filter(|key| !key.is_empty());
    tracing::info!(openai = openai_key.is_some(), "brain bench OpenAI");
    let openai = openai_key
        .map(|key| {
            anyhow::Ok(brain_gateway_inbound::axum_router::openai_router(
                brain_gateway_core::service::BrainGateway::new(
                    brain_gateway_outbound::openai::OpenaiWire::new(
                        brain_gateway_outbound::openai::OPENAI_API_URL,
                        key,
                    )?,
                    crate::brain_gateways::AccessCallers(access.clone()),
                    Arc::new(brain_gateway_core::ports::NoScreenNotices),
                    recorder.clone(),
                    Arc::new(brain_gateway_core::ports::NoWakeStamps),
                    tokio_util::task::TaskTracker::new(),
                ),
            ))
        })
        .transpose()?
        .unwrap_or_default();
    let gemini_key = GoogleGenerativeAiApiKey::new();
    let gemini_key = gemini_key
        .as_ref()
        .and_then(GoogleGenerativeAiApiKey::value)
        .map(str::trim)
        .filter(|key| !key.is_empty());
    let gemini_4_key = GoogleGeminiFrontierApiKey::new();
    let gemini_4_key = gemini_4_key
        .as_ref()
        .and_then(GoogleGeminiFrontierApiKey::value)
        .map(str::trim)
        .filter(|key| !key.is_empty());
    tracing::info!(
        gemini = gemini_key.is_some(),
        gemini_4 = gemini_4_key.is_some(),
        "brain bench Gemini"
    );
    let gemini_4_host = macro_service_urls::GoogleGenerativeAiApiUrl::dev();
    let google = gemini_key
        .map(|key| {
            anyhow::Ok(brain_gateway_inbound::axum_router::google_router(
                brain_gateway_core::service::BrainGateway::new(
                    brain_gateway_outbound::google::GoogleWire::new(
                        macro_service_urls::GoogleGenerativeAiApiUrl::new()?.as_str(),
                        key,
                        gemini_4_key.map(|key| (gemini_4_host.as_str(), key)),
                    )?,
                    crate::brain_gateways::AccessCallers(access.clone()),
                    Arc::new(brain_gateway_core::ports::NoScreenNotices),
                    recorder.clone(),
                    Arc::new(brain_gateway_core::ports::NoWakeStamps),
                    tokio_util::task::TaskTracker::new(),
                ),
            ))
        })
        .transpose()?
        .unwrap_or_default();
    let fireworks = fireworks_gateway::FireworksGateway::new(
        access,
        recorder.clone(),
        runs,
        fireworks_gateway::FIREWORKS_API_URL,
        firework_key.as_ref(),
        tokio_util::task::TaskTracker::new(),
    )?;

    let app = captcha_gateway::router(captcha)
        .merge(fireworks_gateway::router(fireworks))
        .merge(openai)
        .merge(google)
        .merge(
            Router::new()
                .route("/_bench/usage", get(usage))
                .with_state(recorder),
        );
    let listener = tokio::net::TcpListener::bind(args.listen).await?;
    tracing::info!(address = %listener.local_addr()?, "brain bench listening");
    axum::serve(listener, app).await?;
    Ok(())
}

/// The bench's admission is off, so no call is refused for credits and no
/// teammate is ever paused.
struct NeverOutOfCredits;

impl crate::teammates::CreditPauseRecorder for NeverOutOfCredits {
    fn out_of_credits<'a>(
        &'a self,
        _agent: &'a MacroUserIdStr<'static>,
        _payer: &'a MacroUserIdStr<'static>,
        _reason: ai_billing_core::DenyReason,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + 'a>> {
        unreachable!("the bench's admission never refuses")
    }
}
