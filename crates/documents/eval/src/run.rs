//! Runs cases against a model through the production presentation tools,
//! checks the edited decks, and reports pass rate, tokens, cost and time.

use crate::cases::{Case, DeckSource, load_suite, suite_paths};
use crate::checks::{CheckResult, Deck, evaluate};
use crate::host::{DECK_ID, EvalHost};
use crate::replay::{Golden, RecordedCall, golden_path};
use agent::types::{ChatMessage, ChatMessageContent, Role};
use agent::{
    AgentLoop, GeminiReplaySession, StreamPart, ToolResponse, is_gemini_model, to_rig_messages,
};
use ai_toolset::{AsyncToolCollection, ToolSet};
use ai_usage::{AiFeature, NoOpUsageRecorder, UsageContext};
use documents::inbound::toolset::{EditPresentation, ReadPresentation, RenderPresentation};
use futures::StreamExt;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[cfg(test)]
mod test;

/// The system prompt every case runs under. The tools' own descriptions
/// carry the presentation guidance, as they do in the product.
const SYSTEM_PROMPT: &str = "You are Macro's AI assistant, working in the user's \
workspace. Do what the user asks with the tools you have, then reply with one short \
sentence saying what you changed. Do not ask questions: the user is not available.";

/// What a model costs, in dollars per million tokens: (model, input, output).
/// From the `ai_pricing` seed migrations in `crates/macro_db_client/migrations`.
const PRICES: &[(&str, f64, f64)] = &[
    ("gemini-4-hydrogen", 1.50, 7.50),
    ("claude-sonnet-5-5", 2.0, 10.0),
    ("claude-opus-5-5", 4.0, 20.0),
];

/// Options for `presentation_eval run`.
#[derive(Clone, Debug, clap::Args)]
pub struct RunOptions {
    /// Only suites whose file name contains this.
    #[arg(long)]
    pub suite: Option<String>,
    /// Only cases whose id contains this.
    #[arg(long)]
    pub case: Option<String>,
    /// Model to test; defaults to what the native agent runs an Auto turn on.
    #[arg(long)]
    pub model: Option<String>,
    /// Runs per case.
    #[arg(long, default_value_t = 1)]
    pub repeat: u32,
    /// Stop starting cases once the spend passes this many dollars.
    #[arg(long, default_value_t = 10.0)]
    pub max_cost: f64,
    /// Run a model whose price is unknown, so `--max-cost` cannot limit it.
    #[arg(long)]
    pub allow_unpriced: bool,
    /// Write the report (JSON) here.
    #[arg(long)]
    pub report: Option<PathBuf>,
    /// Write each run's final deck into this directory.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Save a passing run's tool calls as the case's golden.
    #[arg(long)]
    pub record_goldens: bool,
}

/// The product's default model for an edit turn.
pub fn default_model() -> String {
    agent::auto_model::resolve(agent::auto_model::AUTO_MODEL).to_owned()
}

/// Dollars for `input` and `output` tokens of `model`, when its price is known.
pub fn cost(model: &str, input: u64, output: u64) -> Option<f64> {
    let name = model.rsplit('/').next().unwrap_or(model);
    PRICES
        .iter()
        .find(|(m, _, _)| *m == name)
        .map(|(_, i, o)| (input as f64 * i + output as f64 * o) / 1e6)
}

/// One run of one case.
#[derive(Clone, Debug, Serialize)]
pub struct CaseRun {
    /// Case id.
    pub id: String,
    /// Every check passed.
    pub passed: bool,
    /// The checks.
    pub checks: Vec<CheckResult>,
    /// The run failed before it could be checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Tool calls, by name.
    pub tool_calls: Vec<String>,
    /// Input tokens.
    pub input_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Dollars, when the model's price is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Wall time.
    pub seconds: f64,
    /// The model's final reply.
    pub reply: String,
}

/// A whole run.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// The model.
    pub model: String,
    /// Cases that passed / were run.
    pub passed: usize,
    /// Runs.
    pub runs: usize,
    /// Dollars, when known.
    pub cost_usd: f64,
    /// Median seconds per run.
    pub median_seconds: f64,
    /// Every run.
    pub cases: Vec<CaseRun>,
    /// Cases skipped (local decks not configured).
    pub skipped: Vec<String>,
}

fn toolset() -> Arc<dyn ToolSet<EvalHost> + Send + Sync> {
    Arc::new(
        AsyncToolCollection::<EvalHost>::new()
            .add_tool::<ReadPresentation, EvalHost>()
            .add_tool::<EditPresentation, EvalHost>()
            .add_tool::<RenderPresentation, EvalHost>(),
    )
}

/// The message a case sends: the deck as an attachment, then the request.
pub fn prompt(case: &Case) -> String {
    format!(
        "The attached presentation has document id {DECK_ID}.\n\n{}",
        case.instruction
    )
}

async fn run_case(
    case: &Case,
    deck: Vec<u8>,
    model: &str,
) -> anyhow::Result<(CaseRun, Vec<u8>, Golden)> {
    let host = EvalHost::with_deck(deck.clone());
    let started = Instant::now();
    let mut agent_loop = AgentLoop::new(Arc::new(NoOpUsageRecorder))
        .with_model(model)
        .with_max_turns(case.budget.max_tool_calls as usize + 1)
        .with_genai_telemetry(false);
    if is_gemini_model(model) {
        agent_loop = agent_loop.with_gemini_replay(GeminiReplaySession::new(Vec::new()), None)?;
    }
    let usage = UsageContext::new(AiFeature::Chat, EvalHost::user());
    let mut session = agent_loop
        .session(toolset(), Arc::new(host.clone()), SYSTEM_PROMPT, usage)
        .await;
    let messages = vec![ChatMessage {
        role: Role::User,
        content: ChatMessageContent::Text(prompt(case)),
        attachments: None,
    }];
    let mut stream = session.send_message(to_rig_messages(&messages)).await?;
    let (mut input, mut output) = (0u64, 0u64);
    let mut calls = Vec::new();
    let mut call_ids = Vec::new();
    // The deck the last successful edit produced: a `saveAs` copy, or the original.
    let mut edited = DECK_ID.to_owned();
    let mut reply = String::new();
    let mut error = None;
    while let Some(part) = stream.next().await {
        match part {
            Ok(StreamPart::Content(text)) => reply.push_str(&text),
            Ok(StreamPart::ToolCall(call)) => {
                call_ids.push(call.id);
                calls.push(RecordedCall {
                    tool: call.name,
                    input: call.json,
                    failed: false,
                });
            }
            Ok(StreamPart::ToolResponse(ToolResponse::Err { id, .. })) => {
                if let Some(index) = call_ids.iter().position(|c| *c == id) {
                    calls[index].failed = true;
                }
            }
            Ok(StreamPart::ToolResponse(ToolResponse::Json { name, json, .. }))
                if name == "EditPresentation" =>
            {
                if let Some(document) = json.get("documentId").and_then(|d| d.as_str()) {
                    edited = document.to_owned();
                }
            }
            Ok(StreamPart::Usage(u)) => {
                input += u.input_tokens;
                output += u.output_tokens;
            }
            Ok(_) => {}
            Err(e) => {
                error = Some(format!("{e:#}"));
                break;
            }
        }
    }
    let after = host.files.latest(&edited).unwrap_or_else(|| deck.clone());
    let checks = match (Deck::open(&deck), Deck::open(&after)) {
        (Ok(before), Ok(mut after)) => evaluate(&case.checks, &before, &mut after),
        (_, Err(e)) | (Err(e), _) => {
            error.get_or_insert(e);
            Vec::new()
        }
    };
    let passed = error.is_none() && !checks.is_empty() && checks.iter().all(|c| c.passed);
    let run = CaseRun {
        id: case.id.clone(),
        passed,
        checks,
        error,
        tool_calls: calls.iter().map(|c| c.tool.clone()).collect(),
        input_tokens: input,
        output_tokens: output,
        cost_usd: cost(model, input, output),
        seconds: started.elapsed().as_secs_f64(),
        reply: reply.trim().to_owned(),
    };
    let golden = Golden {
        model: model.to_owned(),
        calls,
    };
    Ok((run, after, golden))
}

fn median(mut values: Vec<f64>) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

/// Runs the selected cases; `Ok(false)` when any failed.
pub async fn run_cases(options: RunOptions) -> anyhow::Result<bool> {
    let model = options.model.clone().unwrap_or_else(default_model);
    let decks = DeckSource::from_env();
    let mut cases = Vec::new();
    for path in suite_paths()? {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if options.suite.as_deref().is_some_and(|s| !name.contains(s)) {
            continue;
        }
        cases.extend(
            load_suite(&path)?
                .cases
                .into_iter()
                .filter(|c| options.case.as_deref().is_none_or(|f| c.id.contains(f))),
        );
    }
    eprintln!("model {model}, {} cases × {}", cases.len(), options.repeat);
    let mut report = Report {
        model: model.clone(),
        passed: 0,
        runs: 0,
        cost_usd: 0.0,
        median_seconds: 0.0,
        cases: Vec::new(),
        skipped: Vec::new(),
    };
    if cost(&model, 1, 1).is_none() && !options.allow_unpriced {
        anyhow::bail!(
            "{model} has no known price, so --max-cost cannot limit its spend; \
             add it to PRICES or pass --allow-unpriced"
        );
    }
    // Every deck is read before the first paid run, so a missing one fails fast.
    let mut runnable = Vec::new();
    for case in &cases {
        match decks.read(&case.deck) {
            Ok(deck) => runnable.push((case, deck)),
            Err(crate::cases::LoadError::NoLocalDecks(_)) => report.skipped.push(case.id.clone()),
            Err(e) => return Err(e.into()),
        }
    }
    let outcome = run_all(&options, &model, &runnable, &mut report).await;
    report.median_seconds = median(report.cases.iter().map(|c| c.seconds).collect());
    eprintln!(
        "{}/{} passed, ${:.2}, median {:.0}s per run{}",
        report.passed,
        report.runs,
        report.cost_usd,
        report.median_seconds,
        if report.skipped.is_empty() {
            String::new()
        } else {
            format!(
                ", {} skipped (no PRESENTATION_EVAL_LOCAL_DECKS)",
                report.skipped.len()
            )
        }
    );
    // The report keeps every finished run, even when a later one failed.
    if let Some(path) = &options.report {
        std::fs::write(path, serde_json::to_string_pretty(&report)? + "\n")?;
    }
    outcome?;
    Ok(report.passed == report.runs)
}

/// Runs `runnable` into `report`, stopping at the spend limit.
async fn run_all(
    options: &RunOptions,
    model: &str,
    runnable: &[(&Case, Vec<u8>)],
    report: &mut Report,
) -> anyhow::Result<()> {
    'cases: for (case, deck) in runnable {
        for _ in 0..options.repeat {
            if report.cost_usd >= options.max_cost {
                eprintln!("stopping: ${:.2} spent", report.cost_usd);
                break 'cases;
            }
            let (run, after, golden) = run_case(case, deck.clone(), model).await?;
            eprintln!(
                "{} {} ({} calls, {}+{} tokens, ${:.3}, {:.0}s){}",
                if run.passed { "pass" } else { "FAIL" },
                run.id,
                run.tool_calls.len(),
                run.input_tokens,
                run.output_tokens,
                run.cost_usd.unwrap_or(0.0),
                run.seconds,
                run.error
                    .as_deref()
                    .map(|e| format!(" error: {e}"))
                    .unwrap_or_default(),
            );
            for c in run.checks.iter().filter(|c| !c.passed) {
                eprintln!("    {}: {}", c.kind, c.detail);
            }
            if let Some(dir) = &options.out {
                std::fs::create_dir_all(dir)?;
                let file = format!("{}-{}.pptx", run.id.replace('/', "_"), report.runs + 1);
                std::fs::write(dir.join(file), &after)?;
            }
            if options.record_goldens && run.passed {
                let path = golden_path(case);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, serde_json::to_string_pretty(&golden)? + "\n")?;
            }
            report.runs += 1;
            report.passed += usize::from(run.passed);
            report.cost_usd += run.cost_usd.unwrap_or(0.0);
            report.cases.push(run);
        }
    }
    Ok(())
}
