use super::context::program_context;
use super::*;
use code_execution_environment_core::{
    CheckRequest, ExecutionEnvironment, Finished, Frame, ProcessUsage, Program, RunContext,
    RunRequest, RunToken, StartError,
};
use futures::StreamExt;
use std::sync::Arc;
use tokio::sync::{Semaphore, mpsc};
use tokio::time::{Instant, sleep_until};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;

/// Domain service owning admission, queueing, deadlines, and shutdown policy.
#[derive(Clone)]
pub struct ExecutionService {
    environment: Arc<dyn ExecutionEnvironment>,
    limits: Limits,
    admitted: Arc<Semaphore>,
    running: Arc<Semaphore>,
    shutdown: CancellationToken,
    tasks: TaskTracker,
    /// Programs that passed a precheck, oldest first, each good for one run
    /// until it expires.
    prechecked: Arc<std::sync::Mutex<std::collections::VecDeque<Prechecked>>>,
}

/// One admitted run, as it waits for its check and a slot.
struct Job {
    run_id: RunId,
    request: ExecuteRequest,
    environment: RunEnvironment,
    /// Absolute deadline, including queue time.
    deadline: Instant,
}

/// How long past its deadline, or its cancellation, a run's environment
/// has to send its last frame before the run is dropped (which kills it).
const FINISH_GRACE: std::time::Duration = std::time::Duration::from_secs(2);

/// Told to the program's author when its environment can't take it.
const UNAVAILABLE: &str = "code execution is unavailable; run it again shortly";

/// A precheck pass: the program's shape and SHA-256, and when it lapses.
struct Prechecked {
    shape: ContextShape,
    digest: [u8; 32],
    until: Instant,
}

/// How long a pass waits for its run: long enough for an owner to approve.
const PRECHECK_TTL: std::time::Duration = std::time::Duration::from_secs(30 * 60);
/// Passes remembered at once; past it the oldest is forgotten and its run
/// checks it again.
const MAX_PRECHECKED: usize = 4096;

/// What a precheck pass covers: the program's source, and whether it has
/// a module, which decides how `module` is typed. A program without one
/// digests as before modules existed.
fn digest(request: &ExecuteRequest) -> [u8; 32] {
    use sha2::Digest as _;
    let mut digest = sha2::Sha256::new();
    digest.update(request.source.as_bytes());
    if request.module.is_some() {
        digest.update(b"\0module");
    }
    digest.finalize().into()
}

impl ExecutionService {
    /// Validate policy and wire the environment programs run and are
    /// type-checked in. An attended program runs only once `environment`
    /// finds no type errors in it; an unattended one was checked by its host
    /// with the rest of its program before it was saved.
    pub fn new(
        environment: Arc<dyn ExecutionEnvironment>,
        limits: Limits,
    ) -> Result<Self, AdmissionError> {
        limits.validate()?;
        Ok(Self {
            environment,
            admitted: Arc::new(Semaphore::new(limits.max_running + limits.max_queued)),
            running: Arc::new(Semaphore::new(limits.max_running)),
            limits,
            shutdown: CancellationToken::new(),
            tasks: TaskTracker::new(),
            prechecked: Arc::default(),
        })
    }

    /// Admit a request; dropping the handle cancels queued or running work.
    #[tracing::instrument(skip_all, err)]
    pub fn execute(
        &self,
        request: ExecuteRequest,
        environment: RunEnvironment,
    ) -> Result<ExecutionHandle, AdmissionError> {
        if self.shutdown.is_cancelled() {
            return Err(AdmissionError::ShuttingDown);
        }
        if !self.valid_sources(&request) {
            return Err(AdmissionError::InvalidSource);
        }
        if request.module.is_some() && environment.unattended.is_some() {
            return Err(AdmissionError::UnattendedModule);
        }
        let duration = std::time::Duration::from_millis(request.timeout_ms);
        if duration.is_zero() || duration > self.limits.max_duration {
            return Err(AdmissionError::InvalidTimeout);
        }
        let admitted = self
            .admitted
            .clone()
            .try_acquire_owned()
            .map_err(|_| AdmissionError::Busy)?;
        let run_id = RunId(uuid::Uuid::now_v7());
        let cancellation = self.shutdown.child_token();
        let (sender, events) = mpsc::channel(self.limits.max_events * 2 + 1);
        let mut sink = EventSink {
            run_id,
            sender,
            sequence: 0,
            remaining: self.limits.max_events,
            remaining_progress: self.limits.max_events,
            audit: None,
        };
        let service = self.clone();
        let job = Job {
            run_id,
            request,
            environment,
            deadline: Instant::now() + duration,
        };
        let token = cancellation.clone();
        let span = tracing::info_span!(
            "code_execution.run",
            run_id = %run_id.0,
            check = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        self.tasks.spawn(
            async move {
                let _admitted = admitted;
                let outcome = match sink.emit(EventKind::Queued) {
                    Err(error) => error.into(),
                    Ok(()) => service.check_then_run(job, &mut sink, token).await,
                };
                let label = match &outcome {
                    Outcome::Succeeded { .. } => "succeeded",
                    Outcome::Failed { .. } => "failed",
                    Outcome::Cancelled => "cancelled",
                    Outcome::TimedOut => "timed_out",
                };
                tracing::Span::current().record("outcome", label);
                sink.finish(outcome);
            }
            .instrument(span.or_current()),
        );
        Ok(ExecutionHandle {
            run_id,
            events,
            cancellation,
        })
    }

    /// Whether the program, and its module if it has one, are nonempty and
    /// within the source limit each.
    fn valid_sources(&self, request: &ExecuteRequest) -> bool {
        let valid = |source: &str| {
            !source.trim().is_empty() && source.len() <= self.limits.max_source_bytes
        };
        valid(&request.source) && request.module.as_deref().is_none_or(valid)
    }

    /// Type-check an attended program, then run it once a process slot is
    /// free. A program that doesn't check, or that couldn't be checked,
    /// never runs. One [`ProgramExecutor::check_program`] passed for this
    /// run isn't checked again.
    async fn check_then_run(
        &self,
        job: Job,
        sink: &mut EventSink,
        token: CancellationToken,
    ) -> Outcome {
        let span = tracing::Span::current();
        if job.environment.unattended.is_some() {
            span.record("check", "skipped");
        } else if self.take_prechecked(job.environment.shape(), &job.request) {
            span.record("check", "prechecked");
        } else {
            let checked = tokio::select! {
                biased;
                _ = token.cancelled() => return Outcome::Cancelled,
                _ = sink.closed() => return Outcome::Cancelled,
                _ = sleep_until(job.deadline) => return Outcome::TimedOut,
                checked = self.check(&job.request, job.environment.shape()) => checked,
            };
            if let Err((label, failure)) = checked {
                span.record("check", label);
                return failure.into();
            }
            span.record("check", "passed");
        }
        let queued = tracing::info_span!("code_execution.queue");
        tokio::select! {
            biased;
            _ = token.cancelled() => Outcome::Cancelled,
            _ = sink.closed() => Outcome::Cancelled,
            _ = sleep_until(job.deadline) => Outcome::TimedOut,
            permit = self.running.acquire().instrument(queued) => {
                let _permit = permit.expect("execution semaphore is never closed");
                match sink.emit(EventKind::Started) {
                    Err(error) => error.into(),
                    Ok(()) => {
                        self.run(job, sink, token)
                            .instrument(tracing::info_span!(
                                "code_execution.process",
                                start_error = tracing::field::Empty,
                                result_summarized_from_bytes = tracing::field::Empty,
                                module_bytes = tracing::field::Empty,
                                process.exit_code = tracing::field::Empty,
                                process.signal = tracing::field::Empty,
                                process.wall_ms = tracing::field::Empty,
                                process.cpu_ms = tracing::field::Empty,
                                process.peak_rss_kib = tracing::field::Empty,
                                process.killed = tracing::field::Empty,
                                process.warm = tracing::field::Empty,
                                process.out_of_memory = tracing::field::Empty,
                                methods_called = tracing::field::Empty,
                                methods_unapproved = tracing::field::Empty,
                                methods_unapproved_count = tracing::field::Empty,
                                methods_unwatched = tracing::field::Empty,
                            ))
                            .await
                    }
                }
            }
        }
    }

    /// Run `job` in the environment and pump its frames into `sink` until
    /// its last one. The environment enforces the deadline and cancellation
    /// itself; past either by [`FINISH_GRACE`] the run is dropped, which
    /// kills it, so a stuck environment can't hold the slot.
    async fn run(&self, job: Job, sink: &mut EventSink, token: CancellationToken) -> Outcome {
        let span = tracing::Span::current();
        if let Some(module) = &job.request.module {
            span.record("module_bytes", module.len());
        }
        let left = job.deadline.saturating_duration_since(Instant::now());
        let request = RunRequest {
            run_id: job.run_id.0,
            program: Program {
                source: job.request.source,
                module: job.request.module,
                approved_methods: job.request.approved_methods,
            },
            context: RunContext {
                token: RunToken::new(job.environment.token),
                session_id: job.environment.session_id,
                execution_id: job.environment.execution_id,
                endpoints: job.environment.endpoints,
                unattended: job.environment.unattended,
            },
            limits: self.limits.run_limits(left),
        };
        let backstop = tokio::time::sleep_until(job.deadline + FINISH_GRACE);
        tokio::pin!(backstop);
        let started = tokio::select! {
            biased;
            _ = token.cancelled() => return Outcome::Cancelled,
            _ = sink.closed() => return Outcome::Cancelled,
            _ = &mut backstop => return Outcome::TimedOut,
            started = self.environment.run(request, token.clone()) => started,
        };
        let mut frames = match started {
            Ok(frames) => frames,
            Err(error) => {
                span.record("start_error", error.to_string());
                return start_failure(&error);
            }
        };
        let mut cancelling = false;
        loop {
            let frame = tokio::select! {
                biased;
                _ = sink.closed() => return Outcome::Cancelled,
                _ = token.cancelled(), if !cancelling => {
                    // The environment ends the run itself; this only bounds
                    // how long it may take.
                    cancelling = true;
                    backstop.as_mut().reset(Instant::now() + FINISH_GRACE);
                    continue;
                }
                _ = &mut backstop => {
                    tracing::warn!("the run's environment didn't finish it in time; dropping it");
                    return if cancelling { Outcome::Cancelled } else { Outcome::TimedOut };
                }
                frame = frames.next() => frame,
            };
            match frame {
                Some(Frame::Log { level, message }) => {
                    if let Err(error) = sink.emit(EventKind::Log { level, message }) {
                        return error.into();
                    }
                }
                Some(Frame::Progress { value }) => sink.progress(value),
                Some(Frame::Finished(finished)) => return finish(&span, finished, sink),
                None => {
                    tracing::warn!("the run's environment ended it without a result");
                    return ExecutionFailure::new(FailureCode::Internal, UNAVAILABLE).into();
                }
            }
        }
    }

    /// Type-check `request`'s program as one whose context has `shape`, and
    /// `module` when it has a module: `Err` carries the span label and the
    /// failure to end the run with. The module itself isn't type-checked:
    /// its `npm:` imports would need their packages' types, which a check
    /// doesn't download. Deno strips its types when it loads, so a syntax
    /// error in it fails the calls into it.
    async fn check(
        &self,
        request: &ExecuteRequest,
        shape: ContextShape,
    ) -> Result<(), (&'static str, ExecutionFailure)> {
        let source = request.source.as_str();
        if let Some(directive) = CHECK_OPT_OUTS
            .iter()
            .find(|directive| source.contains(**directive))
        {
            return Err((
                "rejected",
                ExecutionFailure::new(
                    FailureCode::Compile,
                    format!(
                        "The program wasn't run: it turns type checking off with {directive}. Remove it and fix the types instead."
                    ),
                ),
            ));
        }
        let checked = self
            .environment
            .check(check_request(source, shape, request.module.is_some()))
            .await;
        match checked {
            Ok(report) if report.diagnostics.is_empty() => Ok(()),
            Ok(report) => Err((
                "rejected",
                type_errors(&report.diagnostics, shape, request.module.is_some()),
            )),
            Err(CheckError::Busy) => Err((
                "busy",
                ExecutionFailure::new(
                    FailureCode::Limit,
                    "The program wasn't run: Macro is busy type-checking other programs. Run it again shortly.",
                ),
            )),
            // The checker's host can't be reached: say so, like a run whose
            // environment is unavailable, so the model retries instead of
            // reading it as a problem with its program.
            Err(CheckError::Unavailable) => Err((
                "unavailable",
                ExecutionFailure::new(
                    FailureCode::Internal,
                    format!("The program wasn't run: {UNAVAILABLE}."),
                ),
            )),
            Err(CheckError::InvalidSource | CheckError::Internal) => Err((
                "failed",
                ExecutionFailure::new(
                    FailureCode::Internal,
                    "The program wasn't run: type-checking it failed. Run it again shortly.",
                ),
            )),
        }
    }

    /// Check a program ahead of its run, so a type error stops it before
    /// its host does anything for it. A pass is remembered for one run of
    /// the same source and shape.
    pub(super) async fn precheck(
        &self,
        request: &ExecuteRequest,
        shape: ContextShape,
        cancellation: CancellationToken,
    ) -> Result<(), Outcome> {
        let span = tracing::info_span!("code_execution.precheck", check = tracing::field::Empty);
        if !self.valid_sources(request) {
            span.record("check", "invalid");
            return Err(ExecutionFailure::new(
                FailureCode::Limit,
                AdmissionError::InvalidSource.to_string(),
            )
            .into());
        }
        // A precheck counts against this executor's admission like a run,
        // so one executor's callers can't fill the checker it shares.
        let Ok(_admitted) = self.admitted.try_acquire() else {
            span.record("check", "busy");
            return Err(ExecutionFailure::new(
                FailureCode::Limit,
                AdmissionError::Busy.to_string(),
            )
            .into());
        };
        let duration =
            std::time::Duration::from_millis(request.timeout_ms).min(self.limits.max_duration);
        let checked = tokio::select! {
            biased;
            _ = cancellation.cancelled() => {
                span.record("check", "cancelled");
                return Err(Outcome::Cancelled);
            }
            _ = tokio::time::sleep(duration) => {
                span.record("check", "timed_out");
                return Err(Outcome::TimedOut);
            }
            checked = self.check(request, shape).instrument(span.clone()) => checked,
        };
        match checked {
            Ok(()) => {
                span.record("check", "passed");
                let mut prechecked = self
                    .prechecked
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let now = Instant::now();
                prechecked.retain(|pass| pass.until > now);
                if prechecked.len() == MAX_PRECHECKED {
                    prechecked.pop_front();
                }
                prechecked.push_back(Prechecked {
                    shape,
                    digest: digest(request),
                    until: now + PRECHECK_TTL,
                });
                Ok(())
            }
            Err((label, failure)) => {
                span.record("check", label);
                Err(failure.into())
            }
        }
    }

    /// Whether `request` passed a precheck for `shape` that no run has used
    /// yet; using it takes it.
    fn take_prechecked(&self, shape: ContextShape, request: &ExecuteRequest) -> bool {
        let mut prechecked = self
            .prechecked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let digest = digest(request);
        let now = Instant::now();
        match prechecked
            .iter()
            .position(|pass| pass.shape == shape && pass.digest == digest && pass.until > now)
        {
            Some(index) => {
                prechecked.remove(index);
                true
            }
            None => false,
        }
    }

    /// Stop admission, cancel executions, and wait for process cleanup.
    pub async fn shutdown(&self) {
        self.shutdown.cancel();
        self.tasks.close();
        self.tasks.wait().await;
    }
}

/// One handle owns one execution and its event feed.
pub struct ExecutionHandle {
    /// Supervisor identity, stable throughout this execution.
    pub run_id: RunId,
    /// Bounded live event feed.
    pub events: mpsc::Receiver<ExecutionEvent>,
    /// Cancels this execution without affecting other sessions.
    pub cancellation: CancellationToken,
}

impl Drop for ExecutionHandle {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}

/// A bounded event writer reserving one channel slot for the terminal event.
pub struct EventSink {
    run_id: RunId,
    sender: mpsc::Sender<ExecutionEvent>,
    sequence: u64,
    remaining: usize,
    remaining_progress: usize,
    /// A permission-gated run's audit, sent with the terminal event.
    audit: Option<MethodAudit>,
}

impl EventSink {
    /// Publish without allowing a slow consumer to stall process supervision.
    pub fn emit(&mut self, kind: EventKind) -> Result<(), ExecutionFailure> {
        if self.remaining == 0 || self.sender.capacity() <= 1 {
            return Err(ExecutionFailure::new(
                FailureCode::Limit,
                "event limit or slow consumer",
            ));
        }
        let event = ExecutionEvent {
            run_id: self.run_id,
            sequence: self.sequence,
            kind,
        };
        self.sender.try_send(event).map_err(|_| {
            ExecutionFailure::new(FailureCode::Limit, "event consumer disconnected")
        })?;
        self.sequence += 1;
        self.remaining -= 1;
        Ok(())
    }

    /// Advisory progress must not fail API work when an observer falls behind.
    pub fn progress(&mut self, value: serde_json::Value) {
        if self.remaining_progress > 0 && self.sender.capacity() > 1 {
            let event = ExecutionEvent {
                run_id: self.run_id,
                sequence: self.sequence,
                kind: EventKind::Progress { value },
            };
            if self.sender.try_send(event).is_ok() {
                self.sequence += 1;
                self.remaining_progress -= 1;
            }
        }
    }

    /// Attach a permission-gated run's audit to its terminal event.
    pub fn set_audit(&mut self, audit: MethodAudit) {
        self.audit = Some(audit);
    }

    /// Resolve when the caller drops its event receiver.
    pub async fn closed(&self) {
        self.sender.closed().await;
    }

    fn finish(self, outcome: Outcome) {
        let _ = self.sender.try_send(ExecutionEvent {
            run_id: self.run_id,
            sequence: self.sequence,
            kind: EventKind::Finished {
                outcome,
                audit: self.audit,
            },
        });
    }
}

/// The run's last frame: its audit to the terminal event, what its process
/// used to the run's span, and its outcome.
fn finish(span: &tracing::Span, finished: Finished, sink: &mut EventSink) -> Outcome {
    if let Some(bytes) = finished.result_summarized_from_bytes {
        span.record("result_summarized_from_bytes", bytes);
    }
    // Reaching the heap limit is the program's own doing: its outcome says
    // so, and the span records it.
    span.record(
        "process.out_of_memory",
        matches!(
            &finished.outcome,
            Outcome::Failed { error } if matches!(error.exceeded, Some(ExceededLimit::Memory { .. }))
        ),
    );
    if let Some(usage) = &finished.usage {
        record_usage(span, usage);
    }
    if let Some(audit) = finished.audit {
        record_audit(span, &audit);
        sink.set_audit(audit);
    }
    finished.outcome
}

/// A run its environment refused to start, as the program's author reads it.
fn start_failure(error: &StartError) -> Outcome {
    match error {
        StartError::Busy => {
            ExecutionFailure::new(FailureCode::Limit, AdmissionError::Busy.to_string()).into()
        }
        StartError::Unavailable | StartError::InvalidRequest(_) => {
            tracing::warn!(error = %error, "the run's environment refused it");
            ExecutionFailure::new(FailureCode::Internal, UNAVAILABLE).into()
        }
    }
}

/// Whole numbers as the signed span fields export.
fn signed(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// How the run's process ended and what it used, on its span.
fn record_usage(span: &tracing::Span, usage: &ProcessUsage) {
    span.record("process.exit_code", usage.exit_code.map(i64::from));
    span.record("process.signal", usage.signal.map(i64::from));
    span.record("process.wall_ms", signed(usage.wall_ms));
    span.record("process.cpu_ms", usage.cpu_ms.map(signed));
    span.record(
        "process.peak_rss_kib",
        usage.peak_memory_bytes.map(|bytes| signed(bytes / 1024)),
    );
    span.record("process.killed", usage.killed);
    span.record("process.warm", usage.warm);
}

/// Unapproved keys named on the run's span; the count says how many in all.
const MAX_SPAN_UNAPPROVED: usize = 32;

/// A permission-gated run's audit on its span, for shadow mode alerts:
/// counts, and the first unapproved keys by name.
fn record_audit(span: &tracing::Span, audit: &MethodAudit) {
    span.record("methods_called", audit.called.len());
    span.record("methods_unapproved_count", audit.unapproved.len());
    span.record("methods_unwatched", audit.unwatched.len());
    if !audit.unapproved.is_empty() {
        let named: Vec<&str> = audit
            .unapproved
            .iter()
            .take(MAX_SPAN_UNAPPROVED)
            .map(String::as_str)
            .collect();
        span.record("methods_unapproved", named.join(","));
        tracing::warn!(
            parent: span,
            unapproved = audit.unapproved.len(),
            "a permission-gated program called SDK members outside its approved set"
        );
    }
}

/// What an attended program's module is checked as.
const PROGRAM_FILE: &str = "main.ts";
/// The program [`warmup_check_request`] checks: it reaches into the SDK's
/// declarations as real programs do.
const WARMUP_PROGRAM: &str = "import type { Document } from '@macro-inc/sdk';\n\
export async function main({ macro }: CodeContext) {\n\
  const documents: Document[] = [];\n\
  return { data: { documents: documents.length, sdk: Boolean(macro) } };\n\
}\n";

/// The check of `source` run with `shape`, with a module or not.
fn check_request(source: &str, shape: ContextShape, module: bool) -> CheckRequest {
    CheckRequest {
        files: vec![SourceFile {
            name: PROGRAM_FILE.to_owned(),
            source: source.to_owned(),
        }],
        declarations: program_context(shape, module),
        imports: check_imports(&SDK_AND_HANDLEBARS_IMPORTS),
    }
}

/// A check of a small, valid program laid out exactly as this service sends
/// real ones (same file names, declarations and imports): what an
/// environment runs once at startup to warm its checker's caches, so its
/// first real check doesn't pay for a cold one. Its result is not used.
pub fn warmup_check_request() -> CheckRequest {
    check_request(WARMUP_PROGRAM, ContextShape::default(), false)
}
/// Type errors shown to the model; it fixes these and sees the rest next time.
const MAX_REPORTED_DIAGNOSTICS: usize = 20;

/// The checker's problems, as the model reads them to fix the program. Each
/// message names its file, line and column (`at main.ts:2:18`).
fn type_errors(diagnostics: &[Diagnostic], shape: ContextShape, module: bool) -> ExecutionFailure {
    let mut message = String::from(
        "The program wasn't run: it doesn't type-check against the Macro SDK. Fix these errors and run it again.\n",
    );
    for diagnostic in diagnostics.iter().take(MAX_REPORTED_DIAGNOSTICS) {
        message.push('\n');
        message.push_str(&diagnostic.message);
        message.push('\n');
        let hint = missing_member_hint(&diagnostic.message)
            .or_else(|| string_union_hint(&diagnostic.message))
            .or_else(|| missing_name_hint(&diagnostic.message, shape, module));
        if let Some(hint) = hint {
            message.push_str(&hint);
            message.push('\n');
        }
    }
    if diagnostics.len() > MAX_REPORTED_DIAGNOSTICS {
        message.push_str(&format!(
            "\n...and {} more errors.\n",
            diagnostics.len() - MAX_REPORTED_DIAGNOSTICS
        ));
    }
    ExecutionFailure::new(FailureCode::Compile, message)
}

/// Comments that would turn the checker off for a program.
const CHECK_OPT_OUTS: [&str; 3] = ["@ts-nocheck", "@ts-ignore", "@ts-expect-error"];

/// Most SDK members a hint lists.
const MAX_HINTED_MEMBERS: usize = 80;

/// For a use of a member an SDK type doesn't have (TS2339; one the checker
/// can suggest a near name for is TS2551 instead), the members it has.
/// Matches bare `'TypeName'.`, generic `'TypeName<...>'.`, and intersections
/// `'TypeName<...> & ...'.` / `'TypeName & ...'.`.
fn missing_member_hint(message: &str) -> Option<String> {
    use nom::Parser as _;
    use nom::bytes::complete::{tag, take_until, take_while1};
    let (rest, _) = take_until::<_, _, ()>("TS2339 [ERROR]: Property '")
        .parse(message)
        .ok()?;
    let (after_name, (_, _, _, type_name)) = (
        tag::<_, _, ()>("TS2339 [ERROR]: Property '"),
        take_until("'"),
        tag("' does not exist on type '"),
        take_while1(|c: char| c.is_ascii_alphanumeric() || c == '_'),
    )
        .parse(rest)
        .ok()?;
    let line = after_name.lines().next()?;
    let after_generic = if line.starts_with('<') {
        let mut depth = 0usize;
        let mut prev = '\0';
        let mut end = None;
        for (idx, ch) in line.char_indices() {
            match ch {
                '<' => depth += 1,
                '>' if prev != '=' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = Some(idx + ch.len_utf8());
                        break;
                    }
                }
                _ => {}
            }
            prev = ch;
        }
        &line[end?..]
    } else {
        line
    };
    let valid_tail = after_generic.starts_with("'.")
        || (after_generic.starts_with(" & ")
            && after_generic.ends_with("'.")
            && !after_generic.contains(" | "));
    if !valid_tail {
        return None;
    }
    let members = sdk_members(type_name)?;
    if members.is_empty() || members.len() > MAX_HINTED_MEMBERS {
        return None;
    }
    Some(format!("  {type_name} has: {}.", members.join(", ")))
}

/// For a string an SDK union type doesn't take (TS2322 on an assignment,
/// TS2345 on an argument), the values it does: the checker names only the
/// type, so a model guesses `'channelMessage'` for `SearchType` again.
fn string_union_hint(message: &str) -> Option<String> {
    use nom::Parser as _;
    use nom::branch::alt;
    use nom::bytes::complete::{tag, take_until, take_while1};
    let (rest, _) = alt((
        take_until::<_, _, ()>("TS2322 [ERROR]: Type '\""),
        take_until("TS2345 [ERROR]: Argument of type '\""),
    ))
    .parse(message)
    .ok()?;
    let (_, (_, _, _, type_name, _)) = (
        alt((
            tag::<_, _, ()>("TS2322 [ERROR]: Type '\""),
            tag("TS2345 [ERROR]: Argument of type '\""),
        )),
        take_until("\"'"),
        alt((
            tag("\"' is not assignable to type '"),
            tag("\"' is not assignable to parameter of type '"),
        )),
        take_while1(|c: char| c.is_ascii_alphanumeric() || c == '_'),
        tag("'."),
    )
        .parse(rest)
        .ok()?;
    let values = sdk_string_literals(type_name)?;
    let values: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
    Some(format!("  {type_name} is one of: {}.", values.join(", ")))
}

/// The fields of `CodeContext` every run's `main` is passed (`domain/context.rs`).
const CONTEXT_FIELDS: [&str; 4] = ["macro", "token", "hosts", "webAppUrl"];
/// The field a run with a module is passed besides.
const MODULE_FIELD: &str = "module";
/// The fields a run in an agent session is passed besides.
const SESSION_FIELDS: [&str; 2] = ["session", "sessionId"];
/// The fields one of a session's code executions is passed besides.
const EXECUTION_FIELDS: [&str; 2] = ["execution", "executionId"];

/// For a name the program uses but never declares (TS2304): a field of
/// `main`'s argument, which a program written as a script has no `main` to
/// take from, or a name the SDK root exports, used without importing it.
fn missing_name_hint(message: &str, shape: ContextShape, module: bool) -> Option<String> {
    use nom::Parser as _;
    use nom::bytes::complete::{tag, take_until, take_while1};
    let (rest, _) = take_until::<_, _, ()>("TS2304 [ERROR]: Cannot find name '")
        .parse(message)
        .ok()?;
    let (_, (_, name, _)) = (
        tag::<_, _, ()>("TS2304 [ERROR]: Cannot find name '"),
        take_while1(|c: char| c.is_ascii_alphanumeric() || c == '_'),
        tag("'."),
    )
        .parse(rest)
        .ok()?;
    let passed = CONTEXT_FIELDS.contains(&name)
        || (module && name == MODULE_FIELD)
        || (shape.session && SESSION_FIELDS.contains(&name))
        || (shape.execution && EXECUTION_FIELDS.contains(&name));
    if passed {
        let fields = if name == "macro" {
            "macro".to_owned()
        } else {
            format!("macro, {name}")
        };
        return Some(format!(
            "  `{name}` is a field of main's argument: export async function main({{ {fields} }}: CodeContext) {{ ... }}"
        ));
    }
    if SESSION_FIELDS.contains(&name) || EXECUTION_FIELDS.contains(&name) {
        return Some(format!(
            "  `{name}` is passed to main only in an agent session's code executions, and this run isn't one."
        ));
    }
    let import = match sdk_root_export(name)? {
        RootExport::Type => "import type",
        RootExport::Value => "import",
    };
    Some(format!(
        "  {name} comes from the SDK: {import} {{ {name} }} from '@macro-inc/sdk';"
    ))
}

#[cfg(test)]
mod test;

mod program;
