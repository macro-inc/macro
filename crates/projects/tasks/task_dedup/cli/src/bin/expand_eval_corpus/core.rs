use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use futures::StreamExt as _;
use serde::Serialize;
use task_dedup_core::eval::{CorpusTask, EvalCorpus, LabeledPair, PairCase, TaskSource};

#[cfg(test)]
mod test;

/// System prompt for independent duplicate verification.
pub(super) const VERIFY_SYSTEM_PROMPT: &str = r#"You decide whether two software tasks are DUPLICATES.

Duplicate means completing one task would substantially complete the other, with no major additional decisions or work — same user-visible outcome and same primary behavior, even if worded differently.

NOT a duplicate when the tasks merely share a feature area, affect the same entity via different behaviors, apply the same action to different integrations/services, or are otherwise separate deliverables.

Judge strictly on whether the same single unit of work completes both."#;

/// Maximum body snippet length included in the mining catalog.
const CATALOG_BODY_SNIPPET_CHARS: usize = 160;

/// One duplicate-detection scenario the corpus must cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Scenario {
    pub(super) case: PairCase,
    /// Ground-truth duplicate label pairs in this scenario carry.
    pub(super) expected_duplicate: bool,
    /// Short key used in generated ids and prompts.
    pub(super) key: &'static str,
    /// Scenario definition shown to the oracle.
    pub(super) definition: &'static str,
}

pub(super) const SCENARIOS: [Scenario; 4] = [
    Scenario {
        case: PairCase::Rephrasing,
        expected_duplicate: true,
        key: "rephrasing",
        definition: "Two tasks that describe the SAME underlying work — completing one would substantially complete the other — but worded differently (different title, phrasing, or terse-vs-verbose). These ARE duplicates.",
    },
    Scenario {
        case: PairCase::SameProjectDifferentAction,
        expected_duplicate: false,
        key: "same_project_different_action",
        definition: "Two tasks in the SAME feature area / project but describing DIFFERENT actions or deliverables (e.g. both about search, but one is ranking and one is pagination). These are NOT duplicates.",
    },
    Scenario {
        case: PairCase::SameActionDifferentIntegration,
        expected_duplicate: false,
        key: "same_action_different_integration",
        definition: "The SAME action applied to a DIFFERENT integration, service, or surface (e.g. 'use new config: service A' vs 'service B', or 'add OAuth for Google' vs 'for Microsoft'). Distinct work, often assigned to different people. These are NOT duplicates.",
    },
    Scenario {
        case: PairCase::Unrelated,
        expected_duplicate: false,
        key: "unrelated",
        definition: "Two tasks from entirely different areas with no meaningful overlap. These are NOT duplicates.",
    },
];

/// A synthetic task pair proposed by the oracle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SynthPair {
    pub(super) a_title: String,
    pub(super) a_body: String,
    pub(super) b_title: String,
    pub(super) b_body: String,
}

/// Per-scenario counts reported in the final summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct ScenarioSummary {
    pub(super) scenario: PairCase,
    pub(super) proposed: usize,
    pub(super) kept: usize,
}

/// Structured result emitted to stdout on success.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(super) enum Report {
    Generate {
        out: PathBuf,
        tasks: usize,
        pairs: usize,
        scenarios: Vec<ScenarioSummary>,
    },
    Mine {
        out: PathBuf,
        loaded_tasks: usize,
        pairs: usize,
        scenarios: Vec<ScenarioSummary>,
    },
}

/// Progress milestones emitted to diagnostics during a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ProgressEvent {
    GenerateProposed { scenario: PairCase, count: usize },
    GenerateVerified { scenario: PairCase, kept: usize },
    MineLoaded { tasks: usize },
    MineProposed { scenario: PairCase, count: usize },
    MineVerified { kept: usize },
}

/// Oracle model port that proposes synthetic or mined task pairs.
pub(super) trait PairOracle {
    async fn propose_synthetic(
        &self,
        scenario: &Scenario,
        count: NonZeroUsize,
    ) -> Result<Vec<SynthPair>>;

    async fn propose_mined(
        &self,
        scenario: &Scenario,
        count: NonZeroUsize,
        catalog: &str,
    ) -> Result<Vec<(String, String)>>;
}

/// Independent verifier port that re-judges whether two tasks are duplicates.
pub(super) trait PairVerifier {
    /// Returns `None` if the verifier call fails so the pair is dropped.
    async fn verify_is_duplicate(&self, a: &str, b: &str) -> Option<bool>;
}

/// Local filesystem port for reading and writing fixture bytes.
pub(super) trait FileStore {
    fn read(&self, path: &Path) -> Result<Vec<u8>>;
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()>;
}

/// Formats a task title and body into the text sent to the verifier.
pub(super) fn full_text(title: &str, body: &str) -> String {
    format!("{}\n{}", title.trim(), body.trim())
}

/// Builds the user prompt sent to the independent verifier.
pub(super) fn verify_user_prompt(a: &str, b: &str) -> String {
    format!("Task A:\n{a}\n\nTask B:\n{b}")
}

/// Builds the system prompt for synthetic pair generation.
pub(super) fn generate_system_prompt(scenario: &Scenario) -> String {
    format!(
        "You author realistic software-engineering task pairs for a duplicate-detection test set. \
         Tasks look like real product/eng backlog items (bugs, features, refactors, infra, UI). \
         Vary the domains widely across pairs. Each task has a concise title and a 1-2 sentence body.\n\n\
         Produce pairs for this scenario:\n{}",
        scenario.definition
    )
}

/// Builds the user prompt for synthetic pair generation.
pub(super) fn generate_user_prompt(count: NonZeroUsize) -> String {
    format!("Generate {count} distinct, varied pairs.")
}

/// Builds the system prompt for mining existing task snapshots.
pub(super) fn mine_system_prompt(scenario: &Scenario) -> String {
    format!(
        "You find pairs of EXISTING tasks that fit a scenario, from a catalog of real tasks \
         (one per line: `id<TAB>title | body`). Only propose pairs you are confident about. \
         Reference tasks by their exact id. Never invent ids.\n\nScenario:\n{}",
        scenario.definition
    )
}

/// Builds the user prompt for mining existing task snapshots.
pub(super) fn mine_user_prompt(catalog: &str, count: NonZeroUsize) -> String {
    format!("Catalog:\n{catalog}\n\nPropose up to {count} high-confidence pairs for this scenario.")
}

/// Builds a compact one-line-per-task catalog for the mining oracle.
pub(super) fn build_catalog(tasks: &[CorpusTask]) -> String {
    tasks
        .iter()
        .map(|task| {
            let body = task.body.replace('\n', " ");
            let body = body.trim();
            let snippet = if body.is_empty() {
                String::new()
            } else {
                format!(
                    " | {}",
                    body.chars()
                        .take(CATALOG_BODY_SNIPPET_CHARS)
                        .collect::<String>()
                )
            };
            format!("{}\t{}{}", task.id, task.title, snippet)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Parses structured oracle output for synthetic pairs.
pub(super) fn parse_synthetic_pairs(value: &serde_json::Value) -> Vec<SynthPair> {
    value
        .get("pairs")
        .and_then(serde_json::Value::as_array)
        .map(|pairs| {
            pairs
                .iter()
                .filter_map(|pair| {
                    Some(SynthPair {
                        a_title: pair.get("a_title")?.as_str()?.to_string(),
                        a_body: pair.get("a_body")?.as_str()?.to_string(),
                        b_title: pair.get("b_title")?.as_str()?.to_string(),
                        b_body: pair.get("b_body")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses structured oracle output for mined task ID pairs.
pub(super) fn parse_mined_pairs(value: &serde_json::Value) -> Vec<(String, String)> {
    value
        .get("pairs")
        .and_then(serde_json::Value::as_array)
        .map(|pairs| {
            pairs
                .iter()
                .filter_map(|pair| {
                    Some((
                        pair.get("a_id")?.as_str()?.to_string(),
                        pair.get("b_id")?.as_str()?.to_string(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Parses structured verifier output for a duplicate verdict.
pub(super) fn parse_duplicate_verdict(value: &serde_json::Value) -> Option<bool> {
    value
        .get("is_duplicate")
        .and_then(serde_json::Value::as_bool)
}

/// Configuration for synthetic pair generation.
pub(super) struct GenerateOptions {
    pub(super) concurrency: NonZeroUsize,
    pub(super) per_scenario: NonZeroUsize,
    pub(super) out: PathBuf,
}

/// Configuration for mining existing task snapshots.
pub(super) struct MineOptions {
    pub(super) concurrency: NonZeroUsize,
    pub(super) prod_paths: Vec<PathBuf>,
    pub(super) per_scenario: NonZeroUsize,
    pub(super) out: PathBuf,
}

/// Generates synthetic pairs across all scenarios, keeping only verifier-agreed labels.
pub(super) async fn generate(
    oracle: &impl PairOracle,
    verifier: &impl PairVerifier,
    store: &impl FileStore,
    options: GenerateOptions,
    mut on_progress: impl FnMut(ProgressEvent),
) -> Result<Report> {
    let GenerateOptions {
        concurrency,
        per_scenario,
        out,
    } = options;
    let mut tasks = Vec::new();
    let mut pairs = Vec::new();
    let mut scenarios = Vec::with_capacity(SCENARIOS.len());

    for scenario in &SCENARIOS {
        let proposed = oracle.propose_synthetic(scenario, per_scenario).await?;
        let proposed_count = proposed.len();
        on_progress(ProgressEvent::GenerateProposed {
            scenario: scenario.case,
            count: proposed_count,
        });

        let mut verified: Vec<(usize, Option<(SynthPair, bool)>)> =
            futures::stream::iter(proposed.into_iter().enumerate())
                .map(|(index, pair)| async move {
                    let verdict = verifier
                        .verify_is_duplicate(
                            &full_text(&pair.a_title, &pair.a_body),
                            &full_text(&pair.b_title, &pair.b_body),
                        )
                        .await;
                    (index, verdict.map(|is_dup| (pair, is_dup)))
                })
                .buffer_unordered(concurrency.get())
                .collect()
                .await;

        // Sort back to oracle proposal order so generated IDs are deterministic.
        verified.sort_by_key(|(index, _)| *index);

        let mut kept = 0usize;
        for (_, item) in verified {
            let Some((pair, verdict)) = item else {
                continue;
            };
            if verdict != scenario.expected_duplicate {
                continue;
            }
            let a_id = format!("gen-{}-{kept}-a", scenario.key);
            let b_id = format!("gen-{}-{kept}-b", scenario.key);
            tasks.push(synth_task(&a_id, &pair.a_title, &pair.a_body));
            tasks.push(synth_task(&b_id, &pair.b_title, &pair.b_body));
            pairs.push(LabeledPair {
                a: a_id,
                b: b_id,
                expected_duplicate: scenario.expected_duplicate,
                case: scenario.case,
                note: Some(format!("generated + verified ({})", scenario.key)),
            });
            kept += 1;
        }

        on_progress(ProgressEvent::GenerateVerified {
            scenario: scenario.case,
            kept,
        });
        scenarios.push(ScenarioSummary {
            scenario: scenario.case,
            proposed: proposed_count,
            kept,
        });
    }

    let task_count = tasks.len();
    let pair_count = pairs.len();
    write_corpus(store, &out, &EvalCorpus { tasks, pairs })?;

    Ok(Report::Generate {
        out,
        tasks: task_count,
        pairs: pair_count,
        scenarios,
    })
}

/// Mines already-anonymized task snapshots for pairs fitting each scenario,
/// keeping only valid, verifier-agreed, unordered-deduplicated pairs.
pub(super) async fn mine(
    oracle: &impl PairOracle,
    verifier: &impl PairVerifier,
    store: &impl FileStore,
    options: MineOptions,
    mut on_progress: impl FnMut(ProgressEvent),
) -> Result<Report> {
    let MineOptions {
        concurrency,
        prod_paths,
        per_scenario,
        out,
    } = options;
    let mut corpus = EvalCorpus::default();
    for path in &prod_paths {
        let bytes = store.read(path)?;
        let parsed = EvalCorpus::from_json(&bytes)
            .map_err(|_| anyhow::anyhow!("failed to parse corpus fixture {}", path.display()))?;
        corpus.merge(parsed);
    }

    let loaded_tasks = corpus.tasks.len();
    on_progress(ProgressEvent::MineLoaded {
        tasks: loaded_tasks,
    });

    let mut proposed_counts = [0usize; SCENARIOS.len()];
    let mut valid_proposals = Vec::new();

    if loaded_tasks > 0 {
        let catalog = build_catalog(&corpus.tasks);
        for (scenario_idx, scenario) in SCENARIOS.iter().enumerate() {
            let proposed = oracle
                .propose_mined(scenario, per_scenario, &catalog)
                .await?;
            proposed_counts[scenario_idx] = proposed.len();
            on_progress(ProgressEvent::MineProposed {
                scenario: scenario.case,
                count: proposed.len(),
            });

            for (a, b) in proposed {
                if a != b && corpus.task(&a).is_some() && corpus.task(&b).is_some() {
                    valid_proposals.push((a, b, scenario.case, scenario.expected_duplicate));
                }
            }
        }
    }

    let mut verified: Vec<(usize, Option<LabeledPair>)> =
        futures::stream::iter(valid_proposals.into_iter().enumerate())
            .map(|(index, (a, b, case, expected))| {
                let corpus = &corpus;
                async move {
                    let pair = async {
                        let task_a = corpus.task(&a)?;
                        let task_b = corpus.task(&b)?;
                        let verdict = verifier
                            .verify_is_duplicate(
                                &full_text(&task_a.title, &task_a.body),
                                &full_text(&task_b.title, &task_b.body),
                            )
                            .await?;
                        if verdict != expected {
                            return None;
                        }
                        Some(LabeledPair {
                            a,
                            b,
                            expected_duplicate: expected,
                            case,
                            note: Some(format!("mined + verified ({})", case.label())),
                        })
                    }
                    .await;
                    (index, pair)
                }
            })
            .buffer_unordered(concurrency.get())
            .collect()
            .await;

    // Sort back to proposal order so unordered deduplication is deterministic.
    verified.sort_by_key(|(index, _)| *index);

    let pairs = deduplicate_unordered(verified.into_iter().filter_map(|(_, pair)| pair));
    on_progress(ProgressEvent::MineVerified { kept: pairs.len() });

    let scenarios = SCENARIOS
        .iter()
        .enumerate()
        .map(|(scenario_idx, scenario)| {
            let kept = pairs
                .iter()
                .filter(|pair| pair.case == scenario.case)
                .count();
            ScenarioSummary {
                scenario: scenario.case,
                proposed: proposed_counts[scenario_idx],
                kept,
            }
        })
        .collect();

    let pair_count = pairs.len();
    write_corpus(
        store,
        &out,
        &EvalCorpus {
            tasks: Vec::new(),
            pairs,
        },
    )?;

    Ok(Report::Mine {
        out,
        loaded_tasks,
        pairs: pair_count,
        scenarios,
    })
}

/// Deduplicates pairs ignoring `(a, b)` vs `(b, a)` order, keeping the first occurrence.
pub(super) fn deduplicate_unordered(
    pairs: impl IntoIterator<Item = LabeledPair>,
) -> Vec<LabeledPair> {
    let mut seen = HashSet::new();
    let mut deduped = Vec::new();
    for pair in pairs {
        let key = if pair.a < pair.b {
            (pair.a.clone(), pair.b.clone())
        } else {
            (pair.b.clone(), pair.a.clone())
        };
        if seen.insert(key) {
            deduped.push(pair);
        }
    }
    deduped
}

fn synth_task(id: &str, title: &str, body: &str) -> CorpusTask {
    CorpusTask {
        id: id.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        owner: None,
        source: TaskSource::Synthetic,
        properties: None,
    }
}

fn write_corpus(store: &impl FileStore, path: &Path, corpus: &EvalCorpus) -> Result<()> {
    let json = corpus
        .to_json()
        .context("failed to serialize eval corpus JSON")?;
    store.write(path, json.as_bytes())
}
