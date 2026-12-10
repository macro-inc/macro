use super::*;
use std::sync::Mutex;

/// Records the module it was asked to run and the methods it was told the
/// program may call.
#[derive(Default)]
struct Recording(Mutex<Vec<(String, Option<String>, Option<BTreeSet<String>>)>>);

#[async_trait]
impl ProgramExecutor for Recording {
    async fn check_program(
        &self,
        _: &ExecuteRequest,
        _: code_execution_core::ContextShape,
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
        self.0
            .lock()
            .unwrap()
            .push((request.source, request.module, request.approved_methods));
        Outcome::Succeeded {
            value: serde_json::json!({"data": 1}),
        }
    }
}

const SDK: &str = "export async function main({ macro }: CodeContext) {\n  return { data: await macro.tasks.list() };\n}\n";

#[tokio::test]
async fn the_runner_runs_sdk_as_the_program_and_hands_over_its_module_and_methods() {
    let executor = Arc::new(Recording::default());
    let runner = ExecutorSdkRunner(executor.clone());
    let (progress, _) = tokio::sync::mpsc::channel(1);
    let approved = BTreeSet::from([MethodKey("tasks.list".into())]);
    let (outcome, _) = runner
        .run(
            &SdkProgram {
                sdk: SDK.into(),
                module: Some("export const f = () => 1;".into()),
            },
            &approved,
            1000,
            RunEnvironment::default(),
            CancellationToken::new(),
            progress,
        )
        .await;
    assert!(matches!(outcome, Outcome::Succeeded { .. }));
    assert_eq!(
        *executor.0.lock().unwrap(),
        [(
            SDK.to_owned(),
            Some("export const f = () => 1;".to_owned()),
            // The backstop audits the run against the analyzer's set.
            Some(BTreeSet::from(["tasks.list".to_owned()])),
        )]
    );
}

/// An allowed permission's fields are named the same on the wire and in the
/// OpenAPI schema the SDK and web types are generated from.
#[test]
fn an_allowed_permission_serializes_as_its_schema_says() {
    let allowed = ExecutionPermission::Allowed {
        asked: Vec::new(),
        answered_by: Some("macro|owner@example.com".into()),
        scope: AllowScope::Once,
    };
    let wire = serde_json::to_value(&allowed).unwrap();
    let mut wire_fields: Vec<&str> = wire
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    wire_fields.sort_unstable();

    let schema =
        serde_json::to_value(<ExecutionPermission as utoipa::PartialSchema>::schema()).unwrap();
    let allowed_schema = schema["oneOf"]
        .as_array()
        .unwrap()
        .iter()
        .find(|variant| variant["properties"]["status"]["enum"][0] == "allowed")
        .unwrap();
    let mut schema_fields: Vec<&str> = allowed_schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    schema_fields.sort_unstable();

    assert_eq!(wire_fields, ["answeredBy", "asked", "scope", "status"]);
    assert_eq!(schema_fields, wire_fields);
}
