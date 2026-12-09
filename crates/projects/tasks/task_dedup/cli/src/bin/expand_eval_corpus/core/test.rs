use std::cell::RefCell;
use std::collections::HashMap;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use task_dedup_core::eval::{CorpusTask, EvalCorpus, PairCase, TaskSource};

use super::*;

#[derive(Default)]
struct InMemoryStore {
    files: RefCell<HashMap<PathBuf, Vec<u8>>>,
}

impl InMemoryStore {
    fn insert_corpus(&self, path: impl Into<PathBuf>, corpus: &EvalCorpus) {
        let bytes = corpus.to_json().expect("serialize fixture").into_bytes();
        self.files.borrow_mut().insert(path.into(), bytes);
    }

    fn insert_bytes(&self, path: impl Into<PathBuf>, bytes: Vec<u8>) {
        self.files.borrow_mut().insert(path.into(), bytes);
    }

    fn read_corpus(&self, path: impl AsRef<Path>) -> EvalCorpus {
        let files = self.files.borrow();
        let bytes = files
            .get(path.as_ref())
            .expect("expected written corpus file");
        EvalCorpus::from_json(bytes).expect("valid written corpus JSON")
    }

    fn contains(&self, path: impl AsRef<Path>) -> bool {
        self.files.borrow().contains_key(path.as_ref())
    }
}

impl FileStore for InMemoryStore {
    fn read(&self, path: &Path) -> Result<Vec<u8>> {
        self.files
            .borrow()
            .get(path)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("read {}: not found", path.display()))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<()> {
        self.files
            .borrow_mut()
            .insert(path.to_path_buf(), bytes.to_vec());
        Ok(())
    }
}

struct FakeModels {
    synthetic: HashMap<PairCase, Vec<SynthPair>>,
    mined: HashMap<PairCase, Vec<(String, String)>>,
    verdicts: HashMap<(String, String), Option<bool>>,
    fail_oracle_on: Option<PairCase>,
    oracle_calls: RefCell<usize>,
}

impl FakeModels {
    fn empty() -> Self {
        Self {
            synthetic: HashMap::new(),
            mined: HashMap::new(),
            verdicts: HashMap::new(),
            fail_oracle_on: None,
            oracle_calls: RefCell::new(0),
        }
    }
}

impl PairOracle for FakeModels {
    async fn propose_synthetic(
        &self,
        scenario: &Scenario,
        _count: NonZeroUsize,
    ) -> Result<Vec<SynthPair>> {
        *self.oracle_calls.borrow_mut() += 1;
        if self.fail_oracle_on == Some(scenario.case) {
            bail!("simulated oracle failure");
        }
        Ok(self
            .synthetic
            .get(&scenario.case)
            .cloned()
            .unwrap_or_default())
    }

    async fn propose_mined(
        &self,
        scenario: &Scenario,
        _count: NonZeroUsize,
        _catalog: &str,
    ) -> Result<Vec<(String, String)>> {
        *self.oracle_calls.borrow_mut() += 1;
        if self.fail_oracle_on == Some(scenario.case) {
            bail!("simulated oracle failure");
        }
        Ok(self.mined.get(&scenario.case).cloned().unwrap_or_default())
    }
}

impl PairVerifier for FakeModels {
    async fn verify_is_duplicate(&self, a: &str, b: &str) -> Option<bool> {
        self.verdicts
            .get(&(a.to_string(), b.to_string()))
            .copied()
            .flatten()
    }
}

fn prod_task(id: &str, title: &str, body: &str) -> CorpusTask {
    CorpusTask {
        id: id.to_string(),
        title: title.to_string(),
        body: body.to_string(),
        owner: Some("user@example.com".to_string()),
        source: TaskSource::Prod,
        properties: None,
    }
}

#[test]
fn prompts_catalog_and_parsers_handle_edge_cases() {
    assert_eq!(full_text("  Title  ", "  Body \n"), "Title\nBody");
    assert_eq!(
        verify_user_prompt("A text", "B text"),
        "Task A:\nA text\n\nTask B:\nB text"
    );

    let scenario = &SCENARIOS[0];
    assert!(generate_system_prompt(scenario).contains(scenario.definition));
    assert_eq!(
        generate_user_prompt(NonZeroUsize::new(5).expect("non-zero")),
        "Generate 5 distinct, varied pairs."
    );
    assert!(mine_system_prompt(scenario).contains(scenario.definition));
    assert!(
        mine_user_prompt("t1\tTitle", NonZeroUsize::new(3).expect("non-zero"))
            .contains("Propose up to 3")
    );

    let long_body = format!("line1\n{}", "x".repeat(200));
    let catalog = build_catalog(&[
        prod_task("t1", "Title only", "   "),
        prod_task("t2", "With body", &long_body),
    ]);
    let lines: Vec<&str> = catalog.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "t1\tTitle only");
    assert!(lines[1].starts_with("t2\tWith body | line1 "));
    assert!(!lines[1].contains('\n'));
    let snippet = lines[1].split(" | ").nth(1).expect("body snippet");
    assert_eq!(snippet.chars().count(), CATALOG_BODY_SNIPPET_CHARS);

    let synth = parse_synthetic_pairs(&serde_json::json!({
        "pairs": [
            {"a_title": "A", "a_body": "a", "b_title": "B", "b_body": "b"},
            {"a_title": "Incomplete"}
        ]
    }));
    assert_eq!(synth.len(), 1);
    assert_eq!(synth[0].a_title, "A");
    assert!(parse_synthetic_pairs(&serde_json::json!({})).is_empty());

    let mined = parse_mined_pairs(&serde_json::json!({
        "pairs": [
            {"a_id": "t1", "b_id": "t2"},
            {"a_id": "missing_b"}
        ]
    }));
    assert_eq!(mined, vec![("t1".to_string(), "t2".to_string())]);
    assert!(parse_mined_pairs(&serde_json::json!({})).is_empty());

    assert_eq!(
        parse_duplicate_verdict(&serde_json::json!({"is_duplicate": true})),
        Some(true)
    );
    assert_eq!(
        parse_duplicate_verdict(&serde_json::json!({"is_duplicate": false})),
        Some(false)
    );
    assert_eq!(parse_duplicate_verdict(&serde_json::json!({})), None);
}

#[tokio::test]
async fn generate_keeps_only_verifier_agreed_pairs_and_writes_consistent_corpus() {
    let mut models = FakeModels::empty();
    models.synthetic.insert(
        PairCase::Rephrasing,
        vec![
            SynthPair {
                a_title: "Add SSO".into(),
                a_body: "Support SAML sign-in".into(),
                b_title: "Implement SAML auth".into(),
                b_body: "Enable SSO login via SAML".into(),
            },
            SynthPair {
                a_title: "Disagreed dup".into(),
                a_body: "Body 1".into(),
                b_title: "Other".into(),
                b_body: "Body 2".into(),
            },
            SynthPair {
                a_title: "Verifier error".into(),
                a_body: "Err 1".into(),
                b_title: "Err 2".into(),
                b_body: "Err 2 body".into(),
            },
        ],
    );
    models.synthetic.insert(
        PairCase::Unrelated,
        vec![
            SynthPair {
                a_title: "Fix sidebar CSS".into(),
                a_body: "Align icons".into(),
                b_title: "Rotate Redis password".into(),
                b_body: "Update secrets".into(),
            },
            SynthPair {
                a_title: "False positive".into(),
                a_body: "FP a".into(),
                b_title: "FP b".into(),
                b_body: "FP b body".into(),
            },
        ],
    );

    // Rephrasing: pair 0 agrees (true), pair 1 disagrees (false), pair 2 fails (None).
    models.verdicts.insert(
        (
            full_text("Add SSO", "Support SAML sign-in"),
            full_text("Implement SAML auth", "Enable SSO login via SAML"),
        ),
        Some(true),
    );
    models.verdicts.insert(
        (
            full_text("Disagreed dup", "Body 1"),
            full_text("Other", "Body 2"),
        ),
        Some(false),
    );
    models.verdicts.insert(
        (
            full_text("Verifier error", "Err 1"),
            full_text("Err 2", "Err 2 body"),
        ),
        None,
    );

    // Unrelated: pair 0 agrees (false), pair 1 disagrees (true).
    models.verdicts.insert(
        (
            full_text("Fix sidebar CSS", "Align icons"),
            full_text("Rotate Redis password", "Update secrets"),
        ),
        Some(false),
    );
    models.verdicts.insert(
        (
            full_text("False positive", "FP a"),
            full_text("FP b", "FP b body"),
        ),
        Some(true),
    );

    let store = InMemoryStore::default();
    let out = PathBuf::from("synthetic.json");
    let mut events = Vec::new();

    let report = generate(
        &models,
        &models,
        &store,
        GenerateOptions {
            concurrency: NonZeroUsize::new(4).expect("non-zero"),
            per_scenario: NonZeroUsize::new(3).expect("non-zero"),
            out: out.clone(),
        },
        |event| events.push(event),
    )
    .await
    .expect("generate succeeds");

    assert_eq!(
        report,
        Report::Generate {
            out: out.clone(),
            tasks: 4,
            pairs: 2,
            scenarios: vec![
                ScenarioSummary {
                    scenario: PairCase::Rephrasing,
                    proposed: 3,
                    kept: 1,
                },
                ScenarioSummary {
                    scenario: PairCase::SameProjectDifferentAction,
                    proposed: 0,
                    kept: 0,
                },
                ScenarioSummary {
                    scenario: PairCase::SameActionDifferentIntegration,
                    proposed: 0,
                    kept: 0,
                },
                ScenarioSummary {
                    scenario: PairCase::Unrelated,
                    proposed: 2,
                    kept: 1,
                },
            ],
        }
    );

    let corpus = store.read_corpus(&out);
    assert!(corpus.dangling_pair_ids().is_empty());
    assert_eq!(corpus.tasks.len(), 4);
    assert_eq!(corpus.pairs.len(), 2);
    assert!(
        corpus
            .tasks
            .iter()
            .all(|task| task.source == TaskSource::Synthetic && task.owner.is_none())
    );
    assert_eq!(corpus.pairs[0].a, "gen-rephrasing-0-a");
    assert_eq!(corpus.pairs[0].b, "gen-rephrasing-0-b");
    assert!(corpus.pairs[0].expected_duplicate);
    assert_eq!(corpus.pairs[1].a, "gen-unrelated-0-a");
    assert_eq!(corpus.pairs[1].b, "gen-unrelated-0-b");
    assert!(!corpus.pairs[1].expected_duplicate);

    assert_eq!(
        events[0],
        ProgressEvent::GenerateProposed {
            scenario: PairCase::Rephrasing,
            count: 3,
        }
    );
    assert_eq!(
        events[1],
        ProgressEvent::GenerateVerified {
            scenario: PairCase::Rephrasing,
            kept: 1,
        }
    );
}

#[tokio::test]
async fn generate_fails_without_writing_when_oracle_errors() {
    let mut models = FakeModels::empty();
    models.fail_oracle_on = Some(PairCase::SameProjectDifferentAction);
    let store = InMemoryStore::default();
    let out = PathBuf::from("out.json");

    let err = generate(
        &models,
        &models,
        &store,
        GenerateOptions {
            concurrency: NonZeroUsize::MIN,
            per_scenario: NonZeroUsize::MIN,
            out: out.clone(),
        },
        |_| {},
    )
    .await
    .expect_err("oracle failure propagates");

    assert!(err.to_string().contains("simulated oracle failure"));
    assert!(!store.contains(&out));
}

#[tokio::test]
async fn mine_merges_fixtures_filters_invalid_ids_verifies_and_deduplicates_unordered() {
    let store = InMemoryStore::default();
    store.insert_corpus(
        "titles.json",
        &EvalCorpus {
            tasks: vec![
                prod_task("t1", "Export CSV", ""),
                prod_task("t2", "Download table as CSV", ""),
            ],
            pairs: Vec::new(),
        },
    );
    store.insert_corpus(
        "bodies.json",
        &EvalCorpus {
            tasks: vec![prod_task("t3", "Add Slack webhook", "Post deploy alerts")],
            pairs: Vec::new(),
        },
    );

    let mut models = FakeModels::empty();
    models.mined.insert(
        PairCase::Rephrasing,
        vec![
            ("t1".into(), "t2".into()),    // valid, verifier agrees (true)
            ("t1".into(), "t1".into()),    // self-pair -> dropped
            ("t1".into(), "ghost".into()), // hallucinated id -> dropped
            ("t2".into(), "t1".into()),    // reversed duplicate -> deduped
            ("t1".into(), "t3".into()),    // verifier disagrees (false) -> dropped
        ],
    );
    models.mined.insert(
        PairCase::SameProjectDifferentAction,
        vec![
            ("t2".into(), "t3".into()), // valid, verifier agrees (false)
        ],
    );
    models.mined.insert(
        PairCase::Unrelated,
        vec![
            ("t3".into(), "t2".into()), // reversed duplicate across scenarios -> deduped
        ],
    );

    let t1 = full_text("Export CSV", "");
    let t2 = full_text("Download table as CSV", "");
    let t3 = full_text("Add Slack webhook", "Post deploy alerts");
    models.verdicts.insert((t1.clone(), t2.clone()), Some(true));
    models.verdicts.insert((t2.clone(), t1.clone()), Some(true));
    models.verdicts.insert((t1, t3.clone()), Some(false));
    models
        .verdicts
        .insert((t2.clone(), t3.clone()), Some(false));
    models.verdicts.insert((t3, t2), Some(false));

    let out = PathBuf::from("mined.json");
    let mut events = Vec::new();
    let report = mine(
        &models,
        &models,
        &store,
        MineOptions {
            concurrency: NonZeroUsize::new(4).expect("non-zero"),
            prod_paths: vec![PathBuf::from("titles.json"), PathBuf::from("bodies.json")],
            per_scenario: NonZeroUsize::new(5).expect("non-zero"),
            out: out.clone(),
        },
        |event| events.push(event),
    )
    .await
    .expect("mine succeeds");

    assert_eq!(
        report,
        Report::Mine {
            out: out.clone(),
            loaded_tasks: 3,
            pairs: 2,
            scenarios: vec![
                ScenarioSummary {
                    scenario: PairCase::Rephrasing,
                    proposed: 5,
                    kept: 1,
                },
                ScenarioSummary {
                    scenario: PairCase::SameProjectDifferentAction,
                    proposed: 1,
                    kept: 1,
                },
                ScenarioSummary {
                    scenario: PairCase::SameActionDifferentIntegration,
                    proposed: 0,
                    kept: 0,
                },
                ScenarioSummary {
                    scenario: PairCase::Unrelated,
                    proposed: 1,
                    kept: 0,
                },
            ],
        }
    );

    let written = store.read_corpus(&out);
    assert!(written.tasks.is_empty(), "mine writes a pairs-only fixture");
    assert_eq!(written.pairs.len(), 2);
    assert_eq!(written.pairs[0].a, "t1");
    assert_eq!(written.pairs[0].b, "t2");
    assert_eq!(written.pairs[0].case, PairCase::Rephrasing);
    assert_eq!(written.pairs[1].a, "t2");
    assert_eq!(written.pairs[1].b, "t3");
    assert_eq!(written.pairs[1].case, PairCase::SameProjectDifferentAction);

    assert_eq!(events[0], ProgressEvent::MineLoaded { tasks: 3 });
    assert_eq!(
        events.last(),
        Some(&ProgressEvent::MineVerified { kept: 2 })
    );
}

#[tokio::test]
async fn mine_skips_oracle_for_empty_corpus_and_rejects_malformed_json() {
    let store = InMemoryStore::default();
    store.insert_corpus("empty.json", &EvalCorpus::default());
    let models = FakeModels::empty();
    let out = PathBuf::from("empty_out.json");

    let report = mine(
        &models,
        &models,
        &store,
        MineOptions {
            concurrency: NonZeroUsize::MIN,
            prod_paths: vec![PathBuf::from("empty.json")],
            per_scenario: NonZeroUsize::MIN,
            out: out.clone(),
        },
        |_| {},
    )
    .await
    .expect("empty mine succeeds");

    assert_eq!(*models.oracle_calls.borrow(), 0);
    assert_eq!(
        report,
        Report::Mine {
            out: out.clone(),
            loaded_tasks: 0,
            pairs: 0,
            scenarios: SCENARIOS
                .iter()
                .map(|scenario| ScenarioSummary {
                    scenario: scenario.case,
                    proposed: 0,
                    kept: 0,
                })
                .collect(),
        }
    );
    assert!(store.read_corpus(&out).pairs.is_empty());

    store.insert_bytes("bad.json", b"secret-content-not-json".to_vec());
    let err = mine(
        &models,
        &models,
        &store,
        MineOptions {
            concurrency: NonZeroUsize::MIN,
            prod_paths: vec![PathBuf::from("bad.json")],
            per_scenario: NonZeroUsize::MIN,
            out: PathBuf::from("never.json"),
        },
        |_| {},
    )
    .await
    .expect_err("malformed JSON fails");
    assert!(err.to_string().contains("bad.json"));
    assert!(!err.to_string().contains("secret-content"));
}
