use super::*;
use code_execution::domain::Outcome;
use serde_json::json;
use std::sync::Mutex;

#[derive(Default)]
struct Credentials(Mutex<Vec<(String, ToolCaller)>>);
#[async_trait]
impl UserExecutionCredentials for Credentials {
    async fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ToolCaller,
        _session: Option<uuid::Uuid>,
    ) -> Result<RunEnvironment, CodeModeError> {
        self.0
            .lock()
            .unwrap()
            .push((user.to_string(), caller.clone()));
        Ok(RunEnvironment {
            token: "run-only-secret".into(),
            ..Default::default()
        })
    }
}

/// Modules kept in memory, by user and execution.
#[derive(Default)]
struct Programs(Mutex<Vec<(String, ExecutionId, String)>>);
#[async_trait]
impl UserPrograms for Programs {
    async fn save(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
        module: &str,
    ) -> Result<(), CodeModeError> {
        self.0
            .lock()
            .unwrap()
            .push((user.to_string(), execution, module.to_owned()));
        Ok(())
    }
    async fn get(
        &self,
        user: &MacroUserIdStr<'static>,
        execution: ExecutionId,
    ) -> Result<Option<String>, CodeModeError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .find(|(owner, id, _)| owner == user.as_ref() && *id == execution)
            .map(|(_, _, module)| module.clone()))
    }
}

struct Returns(Value);
#[async_trait]
impl ProgramExecutor for Returns {
    async fn check_program(
        &self,
        _: &ExecuteRequest,
        _: code_execution::domain::ContextShape,
        _: CancellationToken,
    ) -> Result<(), Outcome> {
        Ok(())
    }
    async fn execute_program(
        &self,
        _: ExecuteRequest,
        _: RunEnvironment,
        _: CancellationToken,
    ) -> Outcome {
        unreachable!("the service should observe progress")
    }
    async fn execute_program_with_progress(
        &self,
        _: ExecuteRequest,
        environment: RunEnvironment,
        _: CancellationToken,
        progress: tokio::sync::mpsc::Sender<Value>,
    ) -> Outcome {
        assert_eq!(environment.token, "run-only-secret");
        assert_eq!(environment.session_id, None);
        assert_eq!(environment.execution_id, None);
        progress
            .send(json!({"id": 1, "service": "agent-harness", "operation": "getAgentCodingPreferences", "status": "started"}))
            .await
            .unwrap();
        progress
            .send(json!({"id": 1, "service": "agent-harness", "operation": "getAgentCodingPreferences", "status": "completed"}))
            .await
            .unwrap();
        Outcome::Succeeded {
            value: self.0.clone(),
        }
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|fixture@example.com").unwrap()
}

fn request() -> ProgramRequest {
    ProgramRequest {
        program: Program::Source("export async function main() { return {data: 42}; }".into()),
        timeout_ms: 30_000,
        language: code_execution::domain::Language::Javascript,
        module: None,
    }
}

#[tokio::test]
async fn runs_as_the_authenticated_user_and_returns_data_with_activity() {
    let credentials = Arc::new(Credentials::default());
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 42}))),
        credentials.clone(),
        Arc::new(Programs::default()),
    );

    let caller = ToolCaller::Agent(bot_id::BotId::new_from_uuid(macro_uuid::Uuid::from_u128(
        0xA1,
    )));
    let receipt = service
        .execute(&user(), &caller, None, request(), CancellationToken::new())
        .await
        .unwrap();

    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(receipt.result, Some(json!({"data": 42})));
    assert_eq!(receipt.error, None);
    assert_eq!(receipt.activity.len(), 1);
    assert_eq!(receipt.activity[0].label, "Get Agent Coding Preferences");
    assert_eq!(
        receipt.activity[0].status,
        super::super::RecordedCallStatus::Completed
    );
    assert_eq!(
        *credentials.0.lock().unwrap(),
        [("macro|fixture@example.com".to_owned(), caller)]
    );
}

#[tokio::test]
async fn review_references_fail_outside_a_session() {
    let service = UserCodeModeService::new(
        Arc::new(Returns(
            json!({"data": 1, "reviews": [{"kind": "email", "id": "x"}]}),
        )),
        Arc::new(Credentials::default()),
        Arc::new(Programs::default()),
    );

    let receipt = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert!(receipt.error.unwrap().contains("reviews are unavailable"));
}

#[tokio::test]
async fn invalid_requests_are_rejected_before_minting_a_credential() {
    let credentials = Arc::new(Credentials::default());
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 1}))),
        credentials.clone(),
        Arc::new(Programs::default()),
    );

    for request in [
        ProgramRequest {
            program: Program::Source(" ".into()),
            timeout_ms: 1000,
            language: code_execution::domain::Language::Javascript,
            module: None,
        },
        ProgramRequest {
            program: Program::Source("export async function main() {}".into()),
            timeout_ms: 30_001,
            language: code_execution::domain::Language::Javascript,
            module: None,
        },
    ] {
        assert!(matches!(
            service
                .execute(
                    &user(),
                    &ToolCaller::ApiKey,
                    None,
                    request,
                    CancellationToken::new()
                )
                .await,
            Err(CodeModeError::Invalid(_))
        ));
    }
    assert!(credentials.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn an_empty_reviews_list_is_dropped() {
    let service = UserCodeModeService::new(
        Arc::new(Returns(json!({"data": 1, "reviews": []}))),
        Arc::new(Credentials::default()),
        Arc::new(Programs::default()),
    );

    let receipt = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(receipt.status, ExecutionStatus::Succeeded);
    assert_eq!(receipt.result, Some(json!({"data": 1})));
}

/// Fails every program at its check, as the checker fails one with type
/// errors; running one is a bug.
struct RejectsTypes;
#[async_trait]
impl ProgramExecutor for RejectsTypes {
    async fn check_program(
        &self,
        _: &ExecuteRequest,
        shape: code_execution::domain::ContextShape,
        _: CancellationToken,
    ) -> Result<(), Outcome> {
        assert_eq!(shape, code_execution::domain::ContextShape::default());
        Err(code_execution::domain::ExecutionFailure::new(
            code_execution::domain::FailureCode::Compile,
            "The program wasn't run: it doesn't type-check against the Macro SDK.",
        )
        .into())
    }
    async fn execute_program(
        &self,
        _: ExecuteRequest,
        _: RunEnvironment,
        _: CancellationToken,
    ) -> Outcome {
        unreachable!("a program with type errors never runs")
    }
}

#[tokio::test]
async fn a_program_with_type_errors_fails_before_minting_a_credential() {
    let credentials = Arc::new(Credentials::default());
    let service = UserCodeModeService::new(
        Arc::new(RejectsTypes),
        credentials.clone(),
        Arc::new(Programs::default()),
    );

    let receipt = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_eq!(receipt.status, ExecutionStatus::Failed);
    assert!(
        receipt
            .error
            .unwrap()
            .contains("doesn't type-check against the Macro SDK")
    );
    assert!(credentials.0.lock().unwrap().is_empty());
}

fn revise(execution: ExecutionId, old_text: &str, new_text: &str) -> ProgramRequest {
    ProgramRequest {
        program: Program::Revision(
            serde_json::from_value(json!({
                "execution_id": execution,
                "edits": [{"old_text": old_text, "new_text": new_text}],
            }))
            .unwrap(),
        ),
        timeout_ms: 30_000,
        language: code_execution::domain::Language::Javascript,
        module: None,
    }
}

/// A program that never type-checked is kept, so its fix sends only the
/// changed line, and the revised module is kept under the new execution.
#[tokio::test]
async fn a_revision_runs_the_users_earlier_module_with_its_edits() {
    let programs = Arc::new(Programs::default());
    let service = UserCodeModeService::new(
        Arc::new(RejectsTypes),
        Arc::new(Credentials::default()),
        programs.clone(),
    );
    let first = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(first.status, ExecutionStatus::Failed);

    let second = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            revise(first.execution_id, "{data: 42}", "{data: 43}"),
            CancellationToken::new(),
        )
        .await
        .unwrap();

    assert_ne!(second.execution_id, first.execution_id);
    assert_eq!(
        programs.get(&user(), second.execution_id).await.unwrap(),
        Some("export async function main() { return {data: 43}; }".to_owned())
    );
}

/// Another user's execution id reads as missing; nothing runs.
#[tokio::test]
async fn another_users_execution_cannot_be_revised() {
    let programs = Arc::new(Programs::default());
    let credentials = Arc::new(Credentials::default());
    let service = UserCodeModeService::new(
        Arc::new(RejectsTypes),
        credentials.clone(),
        programs.clone(),
    );
    let theirs = service
        .execute(
            &user(),
            &ToolCaller::ApiKey,
            None,
            request(),
            CancellationToken::new(),
        )
        .await
        .unwrap();
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com").unwrap();

    let refused = service
        .execute(
            &other,
            &ToolCaller::ApiKey,
            None,
            revise(theirs.execution_id, "{data: 42}", "{data: 43}"),
            CancellationToken::new(),
        )
        .await;

    assert!(
        matches!(&refused, Err(CodeModeError::Invalid(message)) if message.contains("no execution")),
        "{:?}",
        refused.err().map(|error| error.to_string())
    );
    assert_eq!(programs.0.lock().unwrap().len(), 1);
    assert!(credentials.0.lock().unwrap().is_empty());
}
