//! In-memory [`SdkAnalyzer`], [`PermissionHolds`] and [`SdkRunner`] for
//! tests.

use super::{
    Analysis, Diagnostic, HoldAnswer, HoldOutcome, PermissionHold, PermissionHolds, SdkAnalyzer,
    SdkProgram, SdkRunner,
};
use crate::domain::CodeModeError;
use crate::domain::permissions::MethodKey;
use async_trait::async_trait;
use code_execution::domain::{MethodAudit, Outcome, RunEnvironment};
use std::collections::BTreeSet;
use std::sync::Mutex;
use tokio_util::sync::CancellationToken;

/// The text a program carries for [`FakeAnalyzer`] to refuse it.
pub(crate) const UNREADABLE: &str = "UNREADABLE";

/// Reads `@Method.key` words as the methods a program may call, and
/// refuses one containing [`UNREADABLE`] with two diagnostics.
pub(crate) struct FakeAnalyzer;

#[async_trait]
impl SdkAnalyzer for FakeAnalyzer {
    async fn analyze(&self, sdk: &str) -> Result<Analysis, Vec<Diagnostic>> {
        if sdk.contains(UNREADABLE) {
            return Err(vec![
                Diagnostic {
                    rendered: "main.ts:1:7  An SDK object can't be stored in a variable.".into(),
                },
                Diagnostic {
                    rendered: "main.ts:2:1  Computed access on an SDK object isn't allowed.".into(),
                },
            ]);
        }
        Ok(Analysis {
            methods: sdk
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '@'))
                .filter_map(|word| word.strip_prefix('@'))
                .map(Into::into)
                .collect(),
            module_functions: Default::default(),
        })
    }
}

/// Answers every hold with the next queued answer (and records it),
/// waiting for one when none is queued.
#[derive(Default)]
pub(crate) struct FakeHolds {
    answers: Mutex<Vec<HoldAnswer>>,
    pub(crate) holds: Mutex<Vec<PermissionHold>>,
    held: tokio::sync::Notify,
    answered: tokio::sync::Notify,
}

impl FakeHolds {
    /// Answer the next hold with `answer`.
    pub(crate) fn answer(&self, answer: HoldAnswer) {
        self.answers.lock().unwrap().push(answer);
        self.answered.notify_one();
    }

    /// Wait until a hold is made.
    pub(crate) async fn wait_held(&self) {
        self.held.notified().await;
    }

    /// How many holds were made.
    pub(crate) fn count(&self) -> usize {
        self.holds.lock().unwrap().len()
    }
}

#[async_trait]
impl PermissionHolds for FakeHolds {
    async fn hold(&self, hold: PermissionHold) -> Result<HoldOutcome, CodeModeError> {
        self.holds.lock().unwrap().push(hold);
        self.held.notify_one();
        loop {
            let answer = {
                let mut answers = self.answers.lock().unwrap();
                (!answers.is_empty()).then(|| answers.remove(0))
            };
            if let Some(answer) = answer {
                return Ok(HoldOutcome {
                    approval_id: Some("approval-1".into()),
                    answer,
                });
            }
            self.answered.notified().await;
        }
    }
}

/// Records what it ran and returns `{data: "ran"}`.
#[derive(Default)]
pub(crate) struct FakeRunner {
    pub(crate) runs: Mutex<Vec<(SdkProgram, String)>>,
    /// The approved method set each run was given.
    pub(crate) approved: Mutex<Vec<BTreeSet<MethodKey>>>,
}

impl FakeRunner {
    /// How many programs ran.
    pub(crate) fn count(&self) -> usize {
        self.runs.lock().unwrap().len()
    }
}

#[async_trait]
impl SdkRunner for FakeRunner {
    async fn run(
        &self,
        program: &SdkProgram,
        approved: &BTreeSet<MethodKey>,
        _timeout_ms: u64,
        environment: RunEnvironment,
        _cancel: CancellationToken,
        _progress: tokio::sync::mpsc::Sender<serde_json::Value>,
    ) -> (Outcome, Option<MethodAudit>) {
        self.runs
            .lock()
            .unwrap()
            .push((program.clone(), environment.token.clone()));
        self.approved.lock().unwrap().push(approved.clone());
        (
            Outcome::Succeeded {
                value: serde_json::json!({"data": "ran"}),
            },
            None,
        )
    }
}
