//! Runs cases against a model in Code Mode (the production code-mode tools,
//! programs calling the SDK against the eval's storage stub), checks the
//! edited decks, and reports pass rate, tokens, cost and time.

use crate::cases::{Case, DeckSource, heldout_suite_paths, load_suite, suite_paths};
use crate::checks::{CheckResult, Deck, evaluate};
use crate::code::{CodeMode, documentation, invocation};
use crate::host::{DECK_ID, EvalHost};
use crate::judge::{Judgement, Verdict, judge};
use crate::replay::{Golden, RecordedCall, golden_path};
use agent_loop::types::{ChatMessage, ChatMessageContent, Role};
use agent_loop::{AgentLoop, GeminiReplaySession, StreamPart, is_gemini_model, to_rig_messages};
use ai_usage_core::{AiFeature, UsageAmount, UsageContext, UsageEvent, UsageRecorder};
use futures::StreamExt;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[cfg(test)]
mod test;

/// What every case's system prompt starts with; the production code-mode
/// prompt follows it ([`system_prompt`]), and the SDK's own docs carry the
/// presentation guidance, as they do in the product.
const SYSTEM_PROMPT: &str = "You are Macro's AI assistant, working in the user's \
workspace. Do what the user asks with the tools you have, then reply with one short \
sentence saying what you changed. Do not ask questions: the user is not available.";

/// The system prompt: [`SYSTEM_PROMPT`], then the code-mode session prompt.
pub fn system_prompt() -> String {
    format!(
        "{SYSTEM_PROMPT}\n\n{}",
        agent_prompts::CODE_MODE_SESSION_TOOL_USE_PROMPT
    )
}

/// What a model costs, in dollars per million tokens: (model, input, output,
/// cache read, cache write). From the `ai_pricing` seed migrations in
/// `crates/macro_db/macro_db_client/migrations`.
const PRICES: &[(&str, f64, f64, f64, f64)] = &[
    ("gemini-4-hydrogen", 1.50, 7.50, 0.075, 0.0),
    ("gemini-3.8-flash", 0.75, 3.75, 0.075, 0.0),
    ("claude-sonnet-5-5", 2.0, 10.0, 0.20, 2.50),
    ("claude-opus-5-5", 4.0, 20.0, 0.20, 5.0),
];

/// Dollars a run is assumed to have cost when the agent loop metered none
/// of it: it records a prompt's usage when the prompt ends, so a run that
/// fails mid-prompt (such as at the turn limit) reports none. Counted toward
/// `--max-cost` so the cap holds; reported separately.
const UNMETERED_RUN_ESTIMATE_USD: f64 = 0.75;

/// Turns a run may take, as a multiple of its tool-call budget. The budget
/// itself is a check (`tool_budget`); stopping the loop at it would lose the
/// run's usage.
const TURN_LIMIT_FACTOR: usize = 3;

/// The billed tokens of one model call, as the agent loop meters them.
#[derive(Clone, Copy, Debug, Default, Serialize, PartialEq, Eq)]
pub struct Billed {
    /// Input tokens neither read from nor written to a prompt cache.
    pub input: u64,
    /// Output tokens, reasoning included.
    pub output: u64,
    /// Input tokens read from a prompt cache.
    pub cache_read: u64,
    /// Input tokens written to a prompt cache.
    pub cache_write: u64,
}

impl Billed {
    /// Every input token, cached or not.
    pub fn prompt(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }
}

/// Collects the billed usage of a run's model calls.
#[derive(Default)]
pub(crate) struct Tally(std::sync::Mutex<Vec<Billed>>);

impl Tally {
    /// The calls recorded so far.
    pub(crate) fn calls(&self) -> Vec<Billed> {
        self.0.lock().map(|c| c.clone()).unwrap_or_default()
    }
}

impl UsageRecorder for Tally {
    fn record(&self, event: UsageEvent) {
        if let UsageAmount::Tokens {
            input,
            output,
            cache_read,
            cache_write,
        } = event.amount
            && let Ok(mut calls) = self.0.lock()
        {
            calls.push(Billed {
                input,
                output,
                cache_read,
                cache_write,
            });
        }
    }
}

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
    /// Write the report (JSON) here.
    #[arg(long)]
    pub report: Option<PathBuf>,
    /// Write each run's final deck into this directory.
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Have a vision model judge the changed slides of each run whose checks
    /// passed. Reported separately; it does not change `passed`.
    #[arg(long)]
    pub judge: bool,
    /// The judge's model.
    #[arg(long, default_value = crate::judge::DEFAULT_JUDGE_MODEL)]
    pub judge_model: String,
    /// Save a passing run's tool calls as the case's golden.
    #[arg(long)]
    pub record_goldens: bool,
    /// Run the held-out cases (`cases/heldout/`) instead of the tuned ones.
    /// Nothing is tuned against them, and they never get goldens.
    #[arg(long, conflicts_with = "record_goldens")]
    pub heldout: bool,
}

/// The product's default model for an edit turn.
pub fn default_model() -> String {
    agent_loop::auto_model::resolve(agent_loop::auto_model::AUTO_MODEL).to_owned()
}

/// Dollars for `calls` of `model`, when its price is known.
pub fn cost(model: &str, calls: &[Billed]) -> Option<f64> {
    let name = model.rsplit('/').next().unwrap_or(model);
    let (_, i, o, r, w) = PRICES.iter().find(|(m, ..)| *m == name)?;
    Some(
        calls
            .iter()
            .map(|c| {
                c.input as f64 * i
                    + c.output as f64 * o
                    + c.cache_read as f64 * r
                    + c.cache_write as f64 * w
            })
            .sum::<f64>()
            / 1e6,
    )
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
    /// Input tokens, cached or not.
    pub input_tokens: u64,
    /// Input tokens read from a prompt cache.
    pub cache_read_tokens: u64,
    /// Output tokens.
    pub output_tokens: u64,
    /// Each model call's billed tokens, in order.
    pub model_calls: Vec<Billed>,
    /// Each tool result's size in characters, by tool, in order.
    pub tool_result_chars: Vec<(String, usize)>,
    /// Dollars, when the model's price is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// Wall time.
    pub seconds: f64,
    /// The model's final reply.
    pub reply: String,
    /// The render judge's verdict, with `--judge` on a passing run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judge: Option<Judgement>,
    /// What judging the reply (`reply_says` checks) cost, in dollars.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply_judge_cost_usd: Option<f64>,
    /// The agent loop metered none of the run (it failed mid-prompt);
    /// `--max-cost` counts it at an estimate.
    pub unmetered: bool,
}

/// A whole run.
#[derive(Clone, Debug, Serialize)]
pub struct Report {
    /// The model.
    pub model: String,
    /// These were the held-out cases.
    pub heldout: bool,
    /// Cases that passed / were run.
    pub passed: usize,
    /// Runs.
    pub runs: usize,
    /// Dollars, when known.
    pub cost_usd: f64,
    /// Runs the agent loop metered none of, each counted toward `--max-cost`
    /// at an estimate.
    pub unmetered_runs: usize,
    /// Median seconds per run.
    pub median_seconds: f64,
    /// Every run.
    pub cases: Vec<CaseRun>,
    /// Cases skipped (local decks not configured).
    pub skipped: Vec<String>,
    /// Passing runs the judge passed / judged, and what judging cost.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub judged: Option<JudgedSummary>,
}

/// The render judge across a run.
#[derive(Clone, Debug, Default, Serialize)]
pub struct JudgedSummary {
    /// The judge's model.
    pub model: String,
    /// Runs judged.
    pub judged: usize,
    /// Runs the judge passed.
    pub passed: usize,
    /// Runs the judge failed.
    pub failed: usize,
    /// Runs the judge could not judge.
    pub errors: usize,
    /// Runs with no visible change, so nothing to judge.
    pub skipped: usize,
    /// Dollars spent judging.
    pub cost_usd: f64,
}

/// The message a case sends: the deck as an attachment, then the request.
/// A new-deck case says the presentation was just created for the request,
/// as CreateDocument leaves it.
pub fn prompt(case: &Case) -> String {
    if case.deck == crate::cases::BLANK {
        return format!(
            "{}\n\nA new, empty presentation was created for this \
             (macro.documents.createPresentation); its document id is {DECK_ID}.",
            case.instruction
        );
    }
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
    let stub = crate::stub::serve(host.clone()).await?;
    let code = CodeMode::start(&host, stub).await?;
    let started = Instant::now();
    let tally = Arc::new(Tally::default());
    let mut agent_loop = AgentLoop::new(tally.clone())
        .with_model(model)
        .with_max_turns(case.budget.max_tool_calls as usize * TURN_LIMIT_FACTOR + 1)
        .with_genai_telemetry(false);
    if is_gemini_model(model) {
        agent_loop = agent_loop.with_gemini_replay(GeminiReplaySession::new(Vec::new()), None)?;
    }
    let usage = UsageContext::new(AiFeature::Chat, EvalHost::user());
    let mut session = agent_loop
        .session(
            CodeMode::toolset(),
            Arc::new(code.context.clone()),
            &system_prompt(),
            usage,
        )
        .await;
    let request = prompt(case);
    let docs = documentation(&EvalHost::user(), &request).await;
    let messages = vec![ChatMessage {
        role: Role::User,
        content: ChatMessageContent::Text(format!("{}\n{request}\n\n{docs}", invocation())),
        attachments: None,
    }];
    let mut stream = session.send_message(to_rig_messages(&messages)).await?;
    let (mut input, mut output) = (0u64, 0u64);
    let mut calls = Vec::new();
    // The executions each ExecuteCode call ran, by call id, when they
    // succeeded: the golden keeps only those, with the whole module each ran
    // (a `revise` names an execution a replay doesn't have).
    let mut succeeded = std::collections::HashMap::new();
    let mut results = Vec::new();
    let mut reply = String::new();
    let mut error = None;
    while let Some(part) = stream.next().await {
        match part {
            Ok(StreamPart::Content(text)) => reply.push_str(&text),
            Ok(StreamPart::ToolCall(call)) => calls.push((
                call.id,
                RecordedCall {
                    tool: call.name,
                    input: call.json,
                },
            )),
            Ok(StreamPart::Usage(u)) => {
                input += u.input_tokens;
                output += u.output_tokens;
            }
            Ok(StreamPart::ToolResponse(response)) => results.push(match response {
                agent_loop::ToolResponse::Json { id, name, json } => {
                    if json.get("status").and_then(|s| s.as_str()) == Some("succeeded")
                        && let Some(execution) = json.get("executionId").and_then(|e| e.as_str())
                    {
                        succeeded.insert(id, execution.to_owned());
                    }
                    (name, json.to_string().len())
                }
                agent_loop::ToolResponse::Err {
                    name, description, ..
                } => (name, description.len()),
            }),
            Ok(_) => {}
            Err(e) => {
                error = Some(format!("{e:#}"));
                break;
            }
        }
    }
    let after = host.files.latest(DECK_ID).unwrap_or_else(|| deck.clone());
    let checks = match (Deck::open(&deck), Deck::open(&after)) {
        (Ok(before), Ok(mut after)) => evaluate(&case.checks, &before, &mut after),
        (_, Err(e)) | (Err(e), _) => {
            error.get_or_insert(e);
            Vec::new()
        }
    };
    let mut checks = checks;
    if !checks.is_empty() {
        let used = calls.len();
        let allowed = case.budget.max_tool_calls as usize;
        checks.push(CheckResult {
            kind: "tool_budget".to_owned(),
            passed: used <= allowed,
            detail: if used <= allowed {
                String::new()
            } else {
                format!("{used} tool calls, budget {allowed}")
            },
        });
    }
    let passed = error.is_none() && !checks.is_empty() && checks.iter().all(|c| c.passed);
    let billed: Vec<Billed> = tally.0.lock().map(|c| c.clone()).unwrap_or_default();
    let unmetered = billed.is_empty() && input == 0 && output == 0;
    let run = CaseRun {
        id: case.id.clone(),
        passed,
        checks,
        error,
        tool_calls: calls.iter().map(|(_, c)| c.tool.clone()).collect(),
        input_tokens: if billed.is_empty() {
            input
        } else {
            billed.iter().map(Billed::prompt).sum()
        },
        cache_read_tokens: billed.iter().map(|c| c.cache_read).sum(),
        output_tokens: if billed.is_empty() {
            output
        } else {
            billed.iter().map(|c| c.output).sum()
        },
        cost_usd: cost(
            model,
            &if billed.is_empty() {
                vec![Billed {
                    input,
                    output,
                    ..Billed::default()
                }]
            } else {
                billed.clone()
            },
        ),
        model_calls: billed,
        tool_result_chars: results,
        seconds: started.elapsed().as_secs_f64(),
        reply: reply.trim().to_owned(),
        judge: None,
        reply_judge_cost_usd: None,
        unmetered,
    };
    let golden = Golden {
        model: model.to_owned(),
        calls: calls
            .into_iter()
            .filter(|(_, call)| call.tool == "ExecuteCode")
            .filter_map(|(id, call)| {
                let source = code.source(succeeded.get(&id)?)?;
                Some(RecordedCall {
                    tool: call.tool,
                    input: serde_json::json!({
                        "acting_as": call.input.get("acting_as").cloned().unwrap_or("requester".into()),
                        "turn_id": crate::code::TURN.to_string(),
                        "source": source,
                    }),
                })
            })
            .collect(),
        reply: case
            .checks
            .iter()
            .any(|c| matches!(c, crate::checks::Check::ReplySays { .. }))
            .then(|| run.reply.clone()),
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
    let suites = if options.heldout {
        heldout_suite_paths()?
    } else {
        suite_paths()?
    };
    for path in suites {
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
    eprintln!(
        "model {model}, {} {}cases × {}",
        cases.len(),
        if options.heldout { "held-out " } else { "" },
        options.repeat
    );
    let mut report = Report {
        model: model.clone(),
        heldout: options.heldout,
        passed: 0,
        runs: 0,
        cost_usd: 0.0,
        unmetered_runs: 0,
        median_seconds: 0.0,
        cases: Vec::new(),
        skipped: Vec::new(),
        judged: options.judge.then(|| JudgedSummary {
            model: options.judge_model.clone(),
            ..JudgedSummary::default()
        }),
    };
    'cases: for case in &cases {
        let deck = match decks.read_case(case) {
            Ok(deck) => deck,
            Err(crate::cases::LoadError::NoLocalDecks(_)) => {
                report.skipped.push(case.id.clone());
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        for _ in 0..options.repeat {
            let spent = report.cost_usd
                + report.judged.as_ref().map_or(0.0, |j| j.cost_usd)
                + report.unmetered_runs as f64 * UNMETERED_RUN_ESTIMATE_USD;
            if spent >= options.max_cost {
                eprintln!("stopping: ${spent:.2} spent");
                break 'cases;
            }
            let (mut run, after, golden) = run_case(case, deck.clone(), &model).await?;
            judge_replies(case, &mut run, &options.judge_model).await;
            report.cost_usd += run.reply_judge_cost_usd.unwrap_or(0.0);
            if let Some(summary) = report.judged.as_mut().filter(|_| run.passed) {
                let judgement = judge(&summary.model, &case.instruction, &deck, &after).await;
                match (judgement.verdict(), judgement.skipped) {
                    (_, true) => summary.skipped += 1,
                    (Some(Verdict::Pass), _) => summary.passed += 1,
                    (Some(Verdict::Fail), _) => summary.failed += 1,
                    (None, _) => summary.errors += 1,
                }
                summary.judged += usize::from(!judgement.skipped);
                summary.cost_usd += judgement.cost_usd.unwrap_or(0.0);
                run.judge = Some(judgement);
            }
            eprintln!(
                "{} {} ({} calls, {} in ({} cached) + {} out, ${:.3}, {:.0}s){}",
                if run.passed { "pass" } else { "FAIL" },
                run.id,
                run.tool_calls.len(),
                run.input_tokens,
                run.cache_read_tokens,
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
            if let Some(j) = &run.judge {
                match (&j.answer, &j.error) {
                    (Some(answer), _) => {
                        eprintln!(
                            "    judge {:?} (${:.4}){}",
                            answer.verdict,
                            j.cost_usd.unwrap_or(0.0),
                            answer
                                .issues
                                .iter()
                                .map(|i| format!(" [slide {} {:?}: {}]", i.slide, i.kind, i.note))
                                .collect::<String>()
                        );
                    }
                    (None, _) if j.skipped => eprintln!("    judge: nothing visible changed"),
                    (None, error) => {
                        eprintln!("    judge error: {}", error.as_deref().unwrap_or("?"))
                    }
                }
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
            report.unmetered_runs += usize::from(run.unmetered);
            report.cases.push(run);
        }
    }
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
    if let Some(j) = &report.judged {
        eprintln!(
            "judge {}: {} judged, {} passed, {} failed, {} errors, {} with nothing visible, ${:.3}",
            j.model, j.judged, j.passed, j.failed, j.errors, j.skipped, j.cost_usd
        );
    }
    if let Some(path) = &options.report {
        std::fs::write(path, serde_json::to_string_pretty(&report)? + "\n")?;
    }
    Ok(report.passed == report.runs)
}

/// Judges the case's `reply_says` checks on the run's reply, in any
/// language, and adds them to its checks.
async fn judge_replies(case: &Case, run: &mut CaseRun, model: &str) {
    for check in &case.checks {
        let crate::checks::Check::ReplySays { claim } = check else {
            continue;
        };
        let judged = crate::judge::judge_reply(model, &case.instruction, &run.reply, claim).await;
        *run.reply_judge_cost_usd.get_or_insert(0.0) += judged.cost_usd.unwrap_or(0.0);
        run.passed &= judged.says;
        run.checks.push(CheckResult {
            kind: "reply_says".to_owned(),
            passed: judged.says,
            detail: if judged.says {
                String::new()
            } else {
                format!(
                    "the reply doesn't say {claim:?}: {} ({:?})",
                    judged.why, run.reply
                )
            },
        });
    }
}
