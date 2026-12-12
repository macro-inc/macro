//! A scripted [`ExecutionEnvironment`] for callers' tests: it records every
//! request and answers with what the test queued.

use crate::{
    CheckError, CheckReport, CheckRequest, ExecutionEnvironment, Finished, Frame, Frames, Outcome,
    RunRequest, StartError,
};
use async_trait::async_trait;
use futures::StreamExt;
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tokio_util::sync::CancellationToken;

/// The fingerprint an unscripted check reports.
pub const SCRIPTED_FINGERPRINT: &str = "scripted";

/// How one scripted run answers.
#[derive(Debug, Clone)]
pub enum RunScript {
    /// Refuse to start.
    Refuse(StartError),
    /// Stream these frames and end. Without a final [`Frame::Finished`] the
    /// stream ends without one, as a broken environment's would.
    Frames(Vec<Frame>),
    /// Stream these frames, then wait for the run's cancellation and finish
    /// with [`Outcome::Cancelled`]. Never ends otherwise, so a caller's own
    /// deadline backstop is what stops it.
    UntilCancelled(Vec<Frame>),
}

impl RunScript {
    /// A run that succeeds with `value` and nothing else.
    pub fn succeeds(value: serde_json::Value) -> Self {
        Self::Frames(vec![Frame::Finished(Finished {
            outcome: Outcome::Succeeded { value },
            audit: None,
            usage: None,
            result_summarized_from_bytes: None,
        })])
    }
}

/// Plays queued [`RunScript`]s and check answers in order, and records the
/// requests. An unscripted run is refused as [`StartError::Unavailable`]; an
/// unscripted check passes with [`SCRIPTED_FINGERPRINT`].
#[derive(Default)]
pub struct ScriptedEnvironment {
    runs: Mutex<VecDeque<RunScript>>,
    checks: Mutex<VecDeque<Result<CheckReport, CheckError>>>,
    run_requests: Mutex<Vec<RunRequest>>,
    check_requests: Mutex<Vec<CheckRequest>>,
}

impl ScriptedEnvironment {
    /// An environment with nothing scripted.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue the answer to the next run.
    pub fn push_run(&self, script: RunScript) -> &Self {
        lock(&self.runs).push_back(script);
        self
    }

    /// Queue the answer to the next check.
    pub fn push_check(&self, answer: Result<CheckReport, CheckError>) -> &Self {
        lock(&self.checks).push_back(answer);
        self
    }

    /// Every run request so far, in order.
    pub fn run_requests(&self) -> Vec<RunRequest> {
        lock(&self.run_requests).clone()
    }

    /// Every check request so far, in order.
    pub fn check_requests(&self) -> Vec<CheckRequest> {
        lock(&self.check_requests).clone()
    }
}

/// Test support: a poisoned lock only means another test thread panicked.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[async_trait]
impl ExecutionEnvironment for ScriptedEnvironment {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        lock(&self.run_requests).push(request);
        let script = lock(&self.runs)
            .pop_front()
            .unwrap_or(RunScript::Refuse(StartError::Unavailable));
        match script {
            RunScript::Refuse(error) => Err(error),
            RunScript::Frames(frames) => Ok(futures::stream::iter(frames).boxed()),
            RunScript::UntilCancelled(frames) => {
                let cancelled = futures::stream::once(async move {
                    cancel.cancelled_owned().await;
                    Frame::Finished(Finished {
                        outcome: Outcome::Cancelled,
                        audit: None,
                        usage: None,
                        result_summarized_from_bytes: None,
                    })
                });
                Ok(futures::stream::iter(frames).chain(cancelled).boxed())
            }
        }
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        lock(&self.check_requests).push(request);
        lock(&self.checks).pop_front().unwrap_or_else(|| {
            Ok(CheckReport {
                diagnostics: Vec::new(),
                fingerprint: SCRIPTED_FINGERPRINT.to_owned(),
            })
        })
    }
}
