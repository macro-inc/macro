use tokio_util::sync::CancellationToken;

/// Answers every run with what it would have run, so a check is all that
/// stands between an example and success.
struct Accepts;

#[async_trait::async_trait]
impl code_execution_core::CodeRunner for Accepts {
    async fn run(
        &self,
        _job: code_execution_core::ExecutionJob,
        _events: &mut code_execution_core::EventSink,
        _cancellation: CancellationToken,
    ) -> code_execution_core::Outcome {
        code_execution_core::Outcome::Succeeded {
            value: serde_json::Value::Null,
        }
    }
}

#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn every_documented_example_type_checks() {
    use code_execution_core::{
        EventKind, ExecuteRequest, ExecutionService, Limits, Outcome, RunEnvironment,
    };

    let root = tempfile::tempdir().unwrap();
    let binary = tokio::process::Command::new("which")
        .arg("deno")
        .output()
        .await
        .unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let checker = code_execution_outbound::deno::check::DenoChecker::new(
        String::from_utf8(binary.stdout).unwrap().trim().into(),
        root.path().to_owned(),
        2,
        8,
        64 * 1024,
    )
    .await
    .unwrap();
    let service = ExecutionService::new(
        std::sync::Arc::new(Accepts),
        std::sync::Arc::new(checker),
        Limits::default(),
    )
    .unwrap();
    // The guide topics, the compose-routines skill and the SDK's own entity
    // guides, as models read them.
    let guides: Vec<String> = [
        include_str!("../../../../ai/code_mode/agent_code_mode/SKILL.md").to_owned(),
        include_str!("../../../../ai/code_mode/agent_code_mode/inbound/src/toolset/guides/ai.md")
            .to_owned(),
        include_str!(
            "../../../../ai/code_mode/agent_code_mode/inbound/src/toolset/guides/templates.md"
        )
        .to_owned(),
        system_skills::compose_routines::CODE.to_string(),
    ]
    .into_iter()
    .chain(
        agent_code_mode_core::sdk_documentation()
            .iter()
            .filter_map(|entity| entity.guide.clone()),
    )
    .collect();
    let mut examples = 0;
    for guide in &guides {
        // A whole program in any other fence would go unchecked.
        for fence in ["```js\n", "```javascript\n", "```ts\n"] {
            for block in guide.split(fence).skip(1) {
                let source = block.split("```").next().unwrap();
                assert!(
                    !source.contains("export async function main({macro")
                        && !source.contains("export async function main({ macro"),
                    "a program fenced {fence:?} isn't checked:\n{source}"
                );
            }
        }
        for block in guide.split("```typescript\n").skip(1) {
            let source = block.split("```").next().unwrap();
            if !source.contains("export async function main") {
                continue;
            }
            examples += 1;
            let mut handle = service
                .execute(
                    ExecuteRequest {
                        source: source.into(),
                        timeout_ms: 30_000,
                        module: None,
                        approved_methods: None,
                    },
                    // Examples may use the session and the execution.
                    RunEnvironment {
                        session_id: Some(uuid::Uuid::now_v7()),
                        execution_id: Some(uuid::Uuid::now_v7()),
                        ..RunEnvironment::default()
                    },
                )
                .unwrap();
            let outcome = loop {
                match handle.events.recv().await.unwrap().kind {
                    EventKind::Finished { outcome, .. } => break outcome,
                    _ => continue,
                }
            };
            assert!(
                matches!(outcome, Outcome::Succeeded { .. }),
                "{source}\n{outcome:?}"
            );
        }
    }
    assert_eq!(examples, 9);
    service.shutdown().await;
}
