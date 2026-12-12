use super::*;
use async_trait::async_trait;
use code_execution_environment_core::testing::{RunScript, ScriptedEnvironment};
use code_execution_environment_core::{CheckReport, Frames, LogLevel as FrameLevel};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How a [`Fake`] runs programs.
enum Runs {
    /// Until cancelled or past the run's deadline.
    Wait,
    /// At once, answering with the program's source.
    Echo,
}

/// An environment that runs programs as [`Runs`] says and answers every
/// check the same way, keeping what it was asked to check.
struct Fake {
    runs: Runs,
    started: AtomicUsize,
    answer: fn() -> Result<Vec<Diagnostic>, CheckError>,
    checked: std::sync::Mutex<Vec<CheckRequest>>,
}

impl Fake {
    fn waits() -> Self {
        Self::new(Runs::Wait)
    }

    fn echoes() -> Self {
        Self::new(Runs::Echo)
    }

    fn new(runs: Runs) -> Self {
        Self {
            runs,
            started: AtomicUsize::new(0),
            answer: || Ok(Vec::new()),
            checked: Default::default(),
        }
    }

    fn answering(mut self, answer: fn() -> Result<Vec<Diagnostic>, CheckError>) -> Self {
        self.answer = answer;
        self
    }

    /// Runs started so far.
    fn runs(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    fn checked(&self) -> std::sync::MutexGuard<'_, Vec<CheckRequest>> {
        self.checked.lock().unwrap()
    }
}

fn finished(outcome: Outcome) -> Frame {
    Frame::Finished(Finished {
        outcome,
        audit: None,
        usage: None,
        result_summarized_from_bytes: None,
    })
}

#[async_trait]
impl ExecutionEnvironment for Fake {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        self.started.fetch_add(1, Ordering::SeqCst);
        Ok(match self.runs {
            Runs::Echo => futures::stream::iter([finished(Outcome::Succeeded {
                value: serde_json::json!(request.program.source),
            })])
            .boxed(),
            Runs::Wait => {
                let deadline = request.limits.deadline;
                futures::stream::once(async move {
                    finished(tokio::select! {
                        _ = cancel.cancelled() => Outcome::Cancelled,
                        _ = tokio::time::sleep(deadline) => Outcome::TimedOut,
                    })
                })
                .boxed()
            }
        })
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        self.checked.lock().unwrap().push(request);
        (self.answer)().map(|diagnostics| CheckReport {
            diagnostics,
            fingerprint: "test".into(),
        })
    }
}

fn request(timeout_ms: u64) -> ExecuteRequest {
    ExecuteRequest {
        source: "return 42;".into(),
        timeout_ms,
        module: None,
        approved_methods: None,
    }
}

#[tokio::test]
async fn validates_before_admission_and_bounds_queue() {
    let checker = Arc::new(Fake::waits());
    let service = ExecutionService::new(
        checker.clone(),
        Limits {
            max_running: 1,
            max_queued: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    assert!(matches!(
        service.execute(request(0), RunEnvironment::default()),
        Err(AdmissionError::InvalidTimeout)
    ));
    assert!(matches!(
        service.execute(request(30_001), RunEnvironment::default()),
        Err(AdmissionError::InvalidTimeout)
    ));
    assert!(matches!(
        service.execute(
            ExecuteRequest {
                source: " ".into(),
                timeout_ms: 1,
                module: None,
                approved_methods: None,
            },
            RunEnvironment::default()
        ),
        Err(AdmissionError::InvalidSource)
    ));
    let mut first = service
        .execute(request(10_000), RunEnvironment::default())
        .unwrap();
    while !matches!(first.events.recv().await.unwrap().kind, EventKind::Started) {}
    let second = service
        .execute(request(10_000), RunEnvironment::default())
        .unwrap();
    assert!(matches!(
        service.execute(request(1), RunEnvironment::default()),
        Err(AdmissionError::Busy)
    ));
    assert_eq!(checker.runs(), 1);
    drop(first);
    drop(second);
    service.shutdown().await;
    assert!(matches!(
        service.execute(request(1), RunEnvironment::default()),
        Err(AdmissionError::ShuttingDown)
    ));
}

#[tokio::test]
async fn queued_deadline_does_not_start_another_process() {
    let checker = Arc::new(Fake::waits());
    let service = ExecutionService::new(
        checker.clone(),
        Limits {
            max_running: 1,
            max_queued: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    let mut first = service
        .execute(request(10_000), RunEnvironment::default())
        .unwrap();
    while !matches!(first.events.recv().await.unwrap().kind, EventKind::Started) {}
    let mut second = service
        .execute(request(20), RunEnvironment::default())
        .unwrap();
    let mut terminal = None;
    while let Some(event) = second.events.recv().await {
        if let EventKind::Finished { outcome, .. } = event.kind {
            terminal = Some(outcome)
        }
    }
    assert!(matches!(terminal, Some(Outcome::TimedOut)));
    assert_eq!(checker.runs(), 1);
    drop(first);
    service.shutdown().await;
}

#[test]
fn advisory_progress_cannot_consume_the_log_budget() {
    let (sender, mut receiver) = mpsc::channel(5);
    let mut sink = EventSink {
        run_id: RunId(uuid::Uuid::now_v7()),
        sender,
        sequence: 0,
        remaining: 2,
        remaining_progress: 2,
        audit: None,
    };
    sink.progress(serde_json::json!({"event": 1}));
    sink.progress(serde_json::json!({"event": 2}));
    sink.emit(EventKind::Log {
        level: LogLevel::Info,
        message: "still works".into(),
    })
    .unwrap();
    sink.emit(EventKind::Log {
        level: LogLevel::Info,
        message: "second log".into(),
    })
    .unwrap();
    assert_eq!(receiver.try_recv().unwrap().sequence, 0);
    assert_eq!(receiver.try_recv().unwrap().sequence, 1);
    assert_eq!(receiver.try_recv().unwrap().sequence, 2);
    assert_eq!(receiver.try_recv().unwrap().sequence, 3);
    assert!(receiver.try_recv().is_err());
}

#[test]
fn result_budget_must_fit_in_a_frame() {
    assert!(matches!(
        Limits {
            max_frame_bytes: 16 * 1024,
            ..Limits::default()
        }
        .validate(),
        Err(AdmissionError::InvalidLimits)
    ));
    assert!(matches!(
        Limits {
            max_frame_bytes: 16 * 1024,
            max_result_bytes: 16 * 1024,
            ..Limits::default()
        }
        .validate(),
        Err(AdmissionError::InvalidLimits)
    ));
    assert!(
        Limits {
            max_frame_bytes: 16 * 1024,
            max_result_bytes: 16 * 1024 - RESULT_FRAME_OVERHEAD,
            ..Limits::default()
        }
        .validate()
        .is_ok()
    );
}

async fn finish(mut handle: ExecutionHandle) -> Outcome {
    while let Some(event) = handle.events.recv().await {
        if let EventKind::Finished { outcome, .. } = event.kind {
            return outcome;
        }
    }
    panic!("no terminal event");
}

#[tokio::test]
async fn a_program_with_type_errors_never_runs() {
    let checker = Arc::new(Fake::echoes().answering(|| {
            Ok(vec![Diagnostic {
                file: Some("main.ts".into()),
                message: "TS2339 [ERROR]: Property 'classify' does not exist on type 'AiNamespace'.\n  await macro.ai.classify({ input: 'x' });\n                 ~~~~~~~~\n    at main.ts:2:18".into(),
            }])
        }));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let source = "export async function main({ macro }: CodeContext) {\n  await macro.ai.classify({ input: 'x' });\n}\n";
    let outcome = finish(
        service
            .execute(
                ExecuteRequest {
                    source: source.into(),
                    timeout_ms: 10_000,
                    module: None,
                    approved_methods: None,
                },
                RunEnvironment {
                    session_id: Some(uuid::Uuid::now_v7()),
                    execution_id: Some(uuid::Uuid::now_v7()),
                    ..RunEnvironment::default()
                },
            )
            .unwrap(),
    )
    .await;
    let Outcome::Failed { error } = outcome else {
        panic!("expected a failure, got {outcome:?}");
    };
    assert_eq!(error.code, FailureCode::Compile);
    assert!(
        error.message.starts_with(
            "The program wasn't run: it doesn't type-check against the Macro SDK. Fix these errors and run it again.\n\nTS2339 [ERROR]: Property 'classify' does not exist on type 'AiNamespace'.\n  await macro.ai.classify({ input: 'x' });\n                 ~~~~~~~~\n    at main.ts:2:18\n  AiNamespace has: "
        ) && error.message.contains("decide"),
        "{}",
        error.message
    );
    assert_eq!(checker.runs(), 0);
    let checked = checker.checked();
    assert_eq!(checked.len(), 1);
    let CheckRequest {
        files,
        declarations,
        imports,
    } = &checked[0];
    assert_eq!(
        files,
        &vec![SourceFile {
            name: "main.ts".into(),
            source: source.into(),
        }]
    );
    assert!(declarations.contains("session: ReturnType<Macro['agentSessions']['byId']>;"));
    assert!(declarations.contains("execution: CodeExecution;"));
    assert_eq!(*imports, check_imports(&SDK_AND_HANDLEBARS_IMPORTS));
}

#[tokio::test]
async fn a_program_that_checks_runs() {
    let checker = Arc::new(Fake::echoes().answering(|| Ok(Vec::new())));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let outcome = finish(
        service
            .execute(request(10_000), RunEnvironment::default())
            .unwrap(),
    )
    .await;
    assert!(
        matches!(&outcome, Outcome::Succeeded { value } if value == "return 42;"),
        "{outcome:?}"
    );
    assert_eq!(checker.runs(), 1);
    let checked = checker.checked();
    assert_eq!(checked.len(), 1);
    // A public run has no session, so its context declares none.
    assert!(!checked[0].declarations.contains("session"));
}

#[tokio::test]
async fn an_unavailable_checker_fails_the_run_instead_of_running_it_unchecked() {
    for (answer, code, message) in [
        (
            (|| Err(CheckError::Busy)) as fn() -> Result<Vec<Diagnostic>, CheckError>,
            FailureCode::Limit,
            "The program wasn't run: Macro is busy type-checking other programs. Run it again shortly.",
        ),
        (
            || Err(CheckError::Internal),
            FailureCode::Internal,
            "The program wasn't run: type-checking it failed. Run it again shortly.",
        ),
        (
            || Err(CheckError::Unavailable),
            FailureCode::Internal,
            "The program wasn't run: code execution is unavailable; run it again shortly.",
        ),
    ] {
        let checker = Arc::new(Fake::echoes().answering(answer));
        let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
        let outcome = finish(
            service
                .execute(request(10_000), RunEnvironment::default())
                .unwrap(),
        )
        .await;
        let Outcome::Failed { error } = outcome else {
            panic!("expected a failure, got {outcome:?}");
        };
        assert_eq!(error.code, code);
        assert_eq!(error.message, message);
        assert_eq!(checker.runs(), 0);
    }
}

#[tokio::test]
async fn an_unattended_program_runs_without_another_check() {
    let checker = Arc::new(Fake::echoes().answering(|| Err(CheckError::Internal)));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let outcome = finish(
        service
            .execute(
                request(10_000),
                RunEnvironment {
                    unattended: Some(Unattended {
                        arguments: serde_json::Map::new(),
                        dry_run: false,
                    }),
                    ..RunEnvironment::default()
                },
            )
            .unwrap(),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    assert!(checker.checked().is_empty());
}

#[test]
fn every_operation_gets_at_least_one_call() {
    assert!(matches!(
        Limits {
            max_calls_per_operation: 0,
            ..Limits::default()
        }
        .validate(),
        Err(AdmissionError::InvalidLimits)
    ));
}

/// A member the SDK type doesn't have comes back with the members it has, so
/// the model can fix the call without reading the type first.
#[test]
fn a_missing_sdk_member_lists_what_the_type_has() {
    let failure = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2339 [ERROR]: Property 'documents' does not exist on type 'SearchNamespace'.\n  const [doc] = await macro.search.documents('Q4 plan');\n                                   ~~~~~~~~~\n    at main.ts:3:36".into(),
    }], IN_SESSION, false);
    assert_eq!(failure.code, FailureCode::Compile);
    assert!(
        failure
            .message
            .contains("    at main.ts:3:36\n  SearchNamespace has: page, all"),
        "{}",
        failure.message
    );
    // The checker's own suggestion is enough.
    let suggested = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2551 [ERROR]: Property 'pag' does not exist on type 'SearchNamespace'. Did you mean 'page'?\n    at main.ts:3:36".into(),
    }], IN_SESSION, false);
    assert!(!suggested.message.contains("has:"), "{}", suggested.message);
}

/// A string the SDK's union type doesn't take comes back with the values it
/// does, since the checker names only the type.
#[test]
fn a_string_outside_an_sdk_union_lists_the_values_it_takes() {
    let failure = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2322 [ERROR]: Type '\"channelMessage\"' is not assignable to type 'SearchType'.\n    const p = await macro.search.page(q, {types: ['channelMessage']});\n                                                  ~~~~~~~~~~~~~~~~\n    at main.ts:5:51".into(),
    }], IN_SESSION, false);
    assert!(
        failure.message.ends_with(
            "    at main.ts:5:51\n  SearchType is one of: 'document', 'email', 'channel', 'project', 'call', 'calendar_event', 'agent_session', 'chat', 'company'.\n"
        ),
        "{}",
        failure.message
    );
    let argument = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2345 [ERROR]: Argument of type '\"up\"' is not assignable to parameter of type 'SortDirection'.\n    at main.ts:2:9".into(),
    }], IN_SESSION, false);
    assert!(
        argument.message.contains(
            "    at main.ts:2:9\n  SortDirection is one of: 'ascending', 'descending'.\n"
        ),
        "{}",
        argument.message
    );
    // A type that isn't a union of strings gets no hint.
    let object = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2322 [ERROR]: Type '\"page\"' is not assignable to type 'SearchNamespace'.\n    at main.ts:2:9".into(),
    }], IN_SESSION, false);
    assert!(!object.message.contains("is one of"), "{}", object.message);
}

/// A run inside an agent session's code execution, whose `main` gets every field.
const IN_SESSION: ContextShape = ContextShape {
    session: true,
    execution: true,
    sdk_language: false,
};

/// A program written as a script names `macro` (or another field of
/// `main`'s argument) with no `main` to take it from; one that names an SDK
/// type uses it without importing it. Each gets the line that fixes it.
#[test]
fn a_missing_context_field_or_sdk_type_says_where_it_comes_from() {
    let script = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2304 [ERROR]: Cannot find name 'macro'.\nconst task = macro.tasks.byId(id);\n             ~~~~~\n    at main.ts:2:14".into(),
    }], IN_SESSION, false);
    assert!(
        script.message.ends_with(
            "    at main.ts:2:14\n  `macro` is a field of main's argument: export async function main({ macro }: CodeContext) { ... }\n"
        ),
        "{}",
        script.message
    );
    let execution = type_errors(
        &[Diagnostic {
            file: Some("main.ts".into()),
            message: "TS2304 [ERROR]: Cannot find name 'execution'.\n    at main.ts:3:40".into(),
        }],
        IN_SESSION,
        false,
    );
    assert!(
        execution.message.ends_with(
            "    at main.ts:3:40\n  `execution` is a field of main's argument: export async function main({ macro, execution }: CodeContext) { ... }\n"
        ),
        "{}",
        execution.message
    );
    let sdk_type = type_errors(&[Diagnostic {
        file: Some("main.ts".into()),
        message: "TS2304 [ERROR]: Cannot find name 'Channel'.\n  const channels: Channel[] = [];\n                  ~~~~~~~\n    at main.ts:9:19".into(),
    }], IN_SESSION, false);
    assert!(
        sdk_type.message.ends_with(
            "    at main.ts:9:19\n  Channel comes from the SDK: import type { Channel } from '@macro-inc/sdk';\n"
        ),
        "{}",
        sdk_type.message
    );
    // A class is a value too, so it takes a plain import.
    let class = type_errors(
        &[Diagnostic {
            file: Some("main.ts".into()),
            message: "TS2304 [ERROR]: Cannot find name 'Macro'.\n    at main.ts:2:15".into(),
        }],
        IN_SESSION,
        false,
    );
    assert!(
        class.message.ends_with(
            "    at main.ts:2:15\n  Macro comes from the SDK: import { Macro } from '@macro-inc/sdk';\n"
        ),
        "{}",
        class.message
    );
    // Outside a session's code executions, `main` gets no `execution`.
    let outside = type_errors(
        &[Diagnostic {
            file: Some("main.ts".into()),
            message: "TS2304 [ERROR]: Cannot find name 'execution'.\n    at main.ts:3:40".into(),
        }],
        ContextShape::default(),
        false,
    );
    assert!(
        outside.message.ends_with(
            "    at main.ts:3:40\n  `execution` is passed to main only in an agent session's code executions, and this run isn't one.\n"
        ),
        "{}",
        outside.message
    );
    // A name that is neither gets no hint.
    let other = type_errors(
        &[Diagnostic {
            file: Some("main.ts".into()),
            message: "TS2304 [ERROR]: Cannot find name 'nope'.\n    at main.ts:1:1".into(),
        }],
        IN_SESSION,
        false,
    );
    assert!(
        other.message.ends_with("    at main.ts:1:1\n"),
        "{}",
        other.message
    );
}

/// A program checked ahead of its run isn't checked again when it runs, and
/// one that fails its precheck is never run.
#[tokio::test]
async fn a_prechecked_program_runs_without_another_check() {
    let checker = Arc::new(Fake::echoes().answering(|| Ok(Vec::new())));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let shape = ContextShape {
        session: true,
        execution: true,
        sdk_language: false,
    };
    let environment = || RunEnvironment {
        session_id: Some(uuid::Uuid::now_v7()),
        execution_id: Some(uuid::Uuid::now_v7()),
        ..RunEnvironment::default()
    };
    service
        .check_program(&request(10_000), shape, CancellationToken::new())
        .await
        .unwrap();
    assert_eq!(checker.checked().len(), 1);
    let outcome = finish(service.execute(request(10_000), environment()).unwrap()).await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    assert_eq!(checker.checked().len(), 1);
    // The pass was for one run: the next one is checked again.
    let outcome = finish(service.execute(request(10_000), environment()).unwrap()).await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
    assert_eq!(checker.checked().len(), 2);
    // A pass for another shape doesn't count.
    service
        .check_program(
            &request(10_000),
            ContextShape::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    finish(service.execute(request(10_000), environment()).unwrap()).await;
    assert_eq!(checker.checked().len(), 4);
    assert_eq!(checker.runs(), 3);
}

#[tokio::test]
async fn a_failed_precheck_reports_the_type_errors() {
    let checker = Arc::new(Fake::echoes().answering(|| {
        Ok(vec![Diagnostic {
            file: Some("main.ts".into()),
            message: "TS2304 [ERROR]: Cannot find name 'nope'.\n    at main.ts:1:1".into(),
        }])
    }));
    let service = ExecutionService::new(checker, Limits::default()).unwrap();
    let Err(Outcome::Failed { error }) = service
        .check_program(
            &request(10_000),
            ContextShape::default(),
            CancellationToken::new(),
        )
        .await
    else {
        panic!("expected type errors");
    };
    assert_eq!(error.code, FailureCode::Compile);
    assert!(error.message.contains("Cannot find name 'nope'."));
}

/// A precheck takes the executor's admission like a run, so one executor's
/// callers can't fill the checker the others share.
#[tokio::test]
async fn a_precheck_counts_against_admission() {
    let service = ExecutionService::new(
        Arc::new(Fake::waits()),
        Limits {
            max_running: 1,
            max_queued: 1,
            ..Limits::default()
        },
    )
    .unwrap();
    let mut first = service
        .execute(request(10_000), RunEnvironment::default())
        .unwrap();
    while !matches!(first.events.recv().await.unwrap().kind, EventKind::Started) {}
    let second = service
        .execute(request(10_000), RunEnvironment::default())
        .unwrap();
    let Err(Outcome::Failed { error }) = service
        .check_program(
            &request(10_000),
            ContextShape::default(),
            CancellationToken::new(),
        )
        .await
    else {
        panic!("expected busy");
    };
    assert_eq!(error.code, FailureCode::Limit);
    drop(first);
    drop(second);
    service.shutdown().await;
}

/// A program can't turn its check off.
#[tokio::test]
async fn a_program_that_turns_checking_off_is_refused() {
    let checker = Arc::new(Fake::echoes().answering(|| Ok(Vec::new())));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let Err(Outcome::Failed { error }) = service
        .check_program(
            &ExecuteRequest {
                source: "// @ts-nocheck\nexport async function main() { return {data: 1}; }".into(),
                timeout_ms: 10_000,
                module: None,
                approved_methods: None,
            },
            ContextShape::default(),
            CancellationToken::new(),
        )
        .await
    else {
        panic!("expected a refusal");
    };
    assert_eq!(error.code, FailureCode::Compile);
    assert!(error.message.contains("@ts-nocheck"), "{}", error.message);
    assert!(checker.checked().is_empty());
}

#[test]
fn missing_member_hint_covers_type_aliases_generics_and_intersections() {
    let occurrence_hint = missing_member_hint(
        "TS2339 [ERROR]: Property 'start' does not exist on type 'CalendarOccurrence'.\n    at main.ts:4:10",
    )
    .expect("object-literal type alias should produce a hint");
    assert!(
        occurrence_hint.starts_with("  CalendarOccurrence has: ")
            && occurrence_hint.contains("time")
            && occurrence_hint.contains("eventId"),
        "{occurrence_hint}"
    );

    let attendee_hint = missing_member_hint(
        "TS2339 [ERROR]: Property 'name' does not exist on type 'CalendarAttendee'.\n    at main.ts:5:10",
    )
    .expect("CalendarAttendee type alias should produce a hint");
    assert!(
        attendee_hint.starts_with("  CalendarAttendee has: ")
            && attendee_hint.contains("displayName")
            && attendee_hint.contains("email"),
        "{attendee_hint}"
    );

    let generic_intersection_hint = missing_member_hint(
        "TS2339 [ERROR]: Property 'handle' does not exist on type 'WorkspaceEntry<\"call\", \"call\", CallRecord> & { createdBy: string; }'.\n    at main.ts:8:12",
    )
    .expect("generic intersection type should produce base type hint");
    assert_eq!(
        generic_intersection_hint,
        "  WorkspaceEntry has: type, id, entity, snapshot, tags."
    );

    let generic_only_hint = missing_member_hint(
        "TS2339 [ERROR]: Property 'handle' does not exist on type 'WorkspaceEntry<\"document\", \"document\", Document>'.\n    at main.ts:9:12",
    )
    .expect("generic type should produce base type hint");
    assert_eq!(
        generic_only_hint,
        "  WorkspaceEntry has: type, id, entity, snapshot, tags."
    );

    // Array and union types should not misfire.
    assert_eq!(
        missing_member_hint(
            "TS2339 [ERROR]: Property 'time' does not exist on type 'CalendarOccurrence[]'."
        ),
        None
    );
    assert_eq!(
        missing_member_hint(
            "TS2339 [ERROR]: Property 'time' does not exist on type 'CalendarOccurrence | undefined'."
        ),
        None
    );
    assert_eq!(
        missing_member_hint(
            "TS2339 [ERROR]: Property 'time' does not exist on type 'CalendarOccurrence & { extra: string } | undefined'."
        ),
        None
    );
}

fn with_module(module: &str) -> ExecuteRequest {
    ExecuteRequest {
        module: Some(module.into()),
        approved_methods: None,
        ..request(10_000)
    }
}

/// A module is admitted only nonempty, within the source limit, and with a
/// program somebody is watching: a routine step can't have one.
#[tokio::test]
async fn a_module_is_admitted_only_valid_and_attended() {
    let service = ExecutionService::new(
        Arc::new(Fake::echoes()),
        Limits {
            max_source_bytes: 16,
            ..Limits::default()
        },
    )
    .unwrap();
    for invalid in [" ", "export const x = 'too long';"] {
        assert!(matches!(
            service.execute(with_module(invalid), RunEnvironment::default()),
            Err(AdmissionError::InvalidSource)
        ));
    }
    assert!(matches!(
        service.execute(
            with_module("export {}"),
            RunEnvironment {
                unattended: Some(Unattended {
                    arguments: serde_json::Map::new(),
                    dry_run: false,
                }),
                ..RunEnvironment::default()
            }
        ),
        Err(AdmissionError::UnattendedModule)
    ));
    let outcome = finish(
        service
            .execute(with_module("export {}"), RunEnvironment::default())
            .unwrap(),
    )
    .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }), "{outcome:?}");
}

/// A program with a module is checked with `module` declared, and only the
/// program is checked; a precheck without a module doesn't pass it.
#[tokio::test]
async fn a_program_with_a_module_is_checked_with_module_declared() {
    let checker = Arc::new(Fake::echoes().answering(|| Ok(Vec::new())));
    let service = ExecutionService::new(checker.clone(), Limits::default()).unwrap();
    let shape = ContextShape::default();
    service
        .check_program(&request(10_000), shape, CancellationToken::new())
        .await
        .unwrap();
    finish(
        service
            .execute(with_module("export {}"), RunEnvironment::default())
            .unwrap(),
    )
    .await;
    let checked = checker.checked();
    assert_eq!(
        checked.len(),
        2,
        "the precheck without a module didn't count"
    );
    let CheckRequest {
        files,
        declarations,
        ..
    } = &checked[1];
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "main.ts");
    assert!(declarations.contains("module: { readonly [name: string]: ModuleFunction };"));
    assert!(!checked[0].declarations.contains("module:"));
}

/// An unattended run, which isn't checked, so scripted runs start at once.
fn unattended() -> RunEnvironment {
    RunEnvironment {
        token: "run-token".into(),
        unattended: Some(Unattended {
            arguments: serde_json::Map::new(),
            dry_run: true,
        }),
        ..RunEnvironment::default()
    }
}

async fn events_and_outcome(
    mut handle: ExecutionHandle,
) -> (Vec<EventKind>, Outcome, Option<MethodAudit>) {
    let mut events = Vec::new();
    while let Some(event) = handle.events.recv().await {
        match event.kind {
            EventKind::Finished { outcome, audit } => return (events, outcome, audit),
            kind => events.push(kind),
        }
    }
    panic!("no terminal event");
}

/// A run's frames become its events, its last frame its outcome and audit,
/// and the request carries the run's context and limits.
#[tokio::test]
async fn frames_become_events_and_the_last_one_the_outcome() {
    let environment = Arc::new(ScriptedEnvironment::new());
    let audit = MethodAudit {
        called: ["tasks.create".to_owned()].into(),
        ..MethodAudit::default()
    };
    environment.push_run(RunScript::Frames(vec![
        Frame::Log {
            level: FrameLevel::Info,
            message: "hello".into(),
        },
        Frame::Progress {
            value: serde_json::json!({"step": 1}),
        },
        Frame::Finished(Finished {
            outcome: Outcome::Succeeded {
                value: serde_json::json!(7),
            },
            audit: Some(audit.clone()),
            usage: Some(ProcessUsage {
                exit_code: Some(0),
                wall_ms: 12,
                ..ProcessUsage::default()
            }),
            result_summarized_from_bytes: None,
        }),
    ]));
    let service = ExecutionService::new(
        environment.clone(),
        Limits {
            background: true,
            max_cpu: Some(std::time::Duration::from_secs(5)),
            ..Limits::default()
        },
    )
    .unwrap();
    let (events, outcome, finished_audit) =
        events_and_outcome(service.execute(request(10_000), unattended()).unwrap()).await;
    assert_eq!(
        outcome,
        Outcome::Succeeded {
            value: serde_json::json!(7)
        }
    );
    assert_eq!(finished_audit, Some(audit));
    assert!(matches!(events[0], EventKind::Queued));
    assert!(matches!(events[1], EventKind::Started));
    assert!(matches!(&events[2], EventKind::Log { message, .. } if message == "hello"));
    assert!(matches!(&events[3], EventKind::Progress { value } if value["step"] == 1));
    let requests = environment.run_requests();
    assert_eq!(requests.len(), 1);
    let sent = &requests[0];
    assert_eq!(sent.program.source, "return 42;");
    assert_eq!(sent.context.token.expose(), "run-token");
    assert!(sent.context.unattended.as_ref().is_some_and(|u| u.dry_run));
    assert_eq!(
        sent.limits.priority,
        code_execution_environment_core::Priority::Background
    );
    assert_eq!(sent.limits.max_cpu, Some(std::time::Duration::from_secs(5)));
    assert!(sent.limits.deadline <= std::time::Duration::from_secs(10));
    assert!(environment.check_requests().is_empty());
}

/// An environment that can't take a run fails it, never runs it elsewhere:
/// busy as a limit the model can wait out, anything else as unavailable.
#[tokio::test]
async fn a_refused_start_fails_the_run() {
    for (refusal, code, message) in [
        (
            StartError::Busy,
            FailureCode::Limit,
            AdmissionError::Busy.to_string(),
        ),
        (
            StartError::Unavailable,
            FailureCode::Internal,
            UNAVAILABLE.to_owned(),
        ),
        (
            StartError::InvalidRequest("hosts"),
            FailureCode::Internal,
            UNAVAILABLE.to_owned(),
        ),
    ] {
        let environment = Arc::new(ScriptedEnvironment::new());
        environment.push_run(RunScript::Refuse(refusal));
        let service = ExecutionService::new(environment, Limits::default()).unwrap();
        let (_, outcome, _) =
            events_and_outcome(service.execute(request(10_000), unattended()).unwrap()).await;
        assert_eq!(outcome, ExecutionFailure::new(code, message).into());
    }
}

/// A stream that ends without its last frame is the environment's failure.
#[tokio::test]
async fn a_stream_without_a_finish_fails_the_run() {
    let environment = Arc::new(ScriptedEnvironment::new());
    environment.push_run(RunScript::Frames(Vec::new()));
    let service = ExecutionService::new(environment, Limits::default()).unwrap();
    let (_, outcome, _) =
        events_and_outcome(service.execute(request(10_000), unattended()).unwrap()).await;
    assert_eq!(
        outcome,
        ExecutionFailure::new(FailureCode::Internal, UNAVAILABLE).into()
    );
}

/// Cancelling a run reaches the environment, whose last frame ends it.
#[tokio::test]
async fn cancelling_reaches_the_environment() {
    let environment = Arc::new(ScriptedEnvironment::new());
    environment.push_run(RunScript::UntilCancelled(vec![Frame::Log {
        level: FrameLevel::Info,
        message: "running".into(),
    }]));
    let service = ExecutionService::new(environment, Limits::default()).unwrap();
    let mut handle = service.execute(request(10_000), unattended()).unwrap();
    while !matches!(
        handle.events.recv().await.unwrap().kind,
        EventKind::Log { .. }
    ) {}
    handle.cancellation.cancel();
    let (_, outcome, _) = events_and_outcome(handle).await;
    assert_eq!(outcome, Outcome::Cancelled);
}

/// An environment that never finishes a run is dropped soon after the
/// deadline, so it can't hold a slot.
#[tokio::test(start_paused = true)]
async fn a_stuck_environment_is_dropped_after_the_deadline() {
    let environment = Arc::new(ScriptedEnvironment::new());
    environment.push_run(RunScript::UntilCancelled(Vec::new()));
    let service = ExecutionService::new(environment, Limits::default()).unwrap();
    let (_, outcome, _) =
        events_and_outcome(service.execute(request(1_000), unattended()).unwrap()).await;
    assert_eq!(outcome, Outcome::TimedOut);
}

/// More frames than the event budget fail the run as a limit.
#[tokio::test]
async fn the_event_budget_bounds_a_run() {
    let environment = Arc::new(ScriptedEnvironment::new());
    let logs = (0..10)
        .map(|index| Frame::Log {
            level: FrameLevel::Info,
            message: index.to_string(),
        })
        .collect();
    environment.push_run(RunScript::Frames(logs));
    let service = ExecutionService::new(
        environment,
        Limits {
            max_events: 4,
            ..Limits::default()
        },
    )
    .unwrap();
    let (_, outcome, _) =
        events_and_outcome(service.execute(request(10_000), unattended()).unwrap()).await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(error.code, FailureCode::Limit);
}

/// An attended program is checked with the SDK and Handlebars, and a check
/// the environment can't reach fails the run like an internal one.
#[tokio::test]
async fn an_unreachable_checker_fails_the_run() {
    let environment = Arc::new(ScriptedEnvironment::new());
    environment.push_check(Err(CheckError::Unavailable));
    let service = ExecutionService::new(environment.clone(), Limits::default()).unwrap();
    let (_, outcome, _) = events_and_outcome(
        service
            .execute(request(10_000), RunEnvironment::default())
            .unwrap(),
    )
    .await;
    let Outcome::Failed { error } = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(error.code, FailureCode::Internal);
    assert!(environment.run_requests().is_empty());
    assert_eq!(
        environment.check_requests()[0].imports,
        check_imports(&SDK_AND_HANDLEBARS_IMPORTS)
    );
}
