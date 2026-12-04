use super::*;
use std::sync::Mutex;

/// Records the module it was asked to run.
#[derive(Default)]
struct Recording(Mutex<Vec<String>>);

#[async_trait]
impl ProgramExecutor for Recording {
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
        request: ExecuteRequest,
        _: RunEnvironment,
        _: CancellationToken,
    ) -> Outcome {
        self.0.lock().unwrap().push(request.source);
        Outcome::Succeeded {
            value: serde_json::json!({"data": 1}),
        }
    }
}

const SDK: &str = "export async function main({ macro }: CodeContext) {\n  return { data: await macro.tasks.list() };\n}\n";

#[tokio::test]
async fn the_interim_runner_runs_sdk_as_the_module_and_refuses_a_module() {
    let executor = Arc::new(Recording::default());
    let runner = InterimSdkRunner(executor.clone());
    let (progress, _) = tokio::sync::mpsc::channel(1);
    let outcome = runner
        .run(
            &SdkProgram {
                sdk: SDK.into(),
                module: None,
            },
            1000,
            RunEnvironment::default(),
            CancellationToken::new(),
            progress.clone(),
        )
        .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }));
    assert_eq!(*executor.0.lock().unwrap(), [SDK]);

    let refused = runner
        .run(
            &SdkProgram {
                sdk: SDK.into(),
                module: Some("export const f = () => 1;".into()),
            },
            1000,
            RunEnvironment::default(),
            CancellationToken::new(),
            progress,
        )
        .await;
    let Outcome::Failed { error } = refused else {
        panic!("a module is refused");
    };
    assert_eq!(error.message, MODULE_UNAVAILABLE);
    assert_eq!(executor.0.lock().unwrap().len(), 1, "nothing more ran");
}
