//! Every whole program a permissions turn's guides carry, and the SDK
//! guidance its prompt inlines in the language, type-checks against the SDK
//! as the gate's runs do (`sdk_language`), with its module when it has one.

use agent_code_mode_inbound::toolset::permissions::{LanguageTopic, in_language};
use tokio_util::sync::CancellationToken;

/// The permissions turn's ExecuteCode description, which carries a program.
const EXECUTE_CODE: &str = include_str!(
    "../../../../ai/code_mode/agent_code_mode/inbound/src/toolset/permissions/execute_code.md"
);

/// A whole program in a guide, with the module it calls.
struct DocProgram {
    topic: String,
    sdk: String,
    module: Option<String>,
}

/// The fenced blocks of `markdown`, in order: (info string, body).
fn blocks(markdown: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = markdown;
    while let Some(start) = rest.find("```") {
        let after = &rest[start + 3..];
        let Some(newline) = after.find('\n') else {
            break;
        };
        let info = after[..newline].trim();
        let body = &after[newline + 1..];
        let Some(end) = body.find("```") else { break };
        found.push((info, &body[..end]));
        rest = &body[end + 3..];
    }
    found
}

/// Each `typescript` block that exports `main`, with the `ts` block (module
/// code) just before it, if any.
fn doc_programs() -> Vec<DocProgram> {
    let mut programs = Vec::new();
    let guides = LanguageTopic::ALL
        .iter()
        .map(|topic| (format!("{topic:?}"), topic.markdown()))
        .chain([("ExecuteCode".to_owned(), EXECUTE_CODE)]);
    for (topic, markdown) in guides {
        let mut module = None;
        for (info, body) in blocks(markdown) {
            match info {
                "ts" => module = Some(body.to_owned()),
                "typescript" if body.contains("export async function main") => {
                    programs.push(DocProgram {
                        topic: topic.clone(),
                        sdk: body.to_owned(),
                        module: module.take(),
                    });
                }
                _ => {}
            }
        }
    }
    programs
}

/// Answers every run with success, so the type check is all that stands
/// between a documented program and success.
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
async fn every_language_example_type_checks() {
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
    // The language guides' programs, and the SDK guidance a permissions
    // turn's prompt inlines as `in_language` rewrites it (the
    // compose-routines skill's example among them).
    let mut programs = doc_programs();
    let inlined = in_language(agent_code_mode_core::inline_guides(
        agent_code_mode_core::GuideHost::Code,
    ));
    for block in inlined.split("```typescript\n").skip(1) {
        let source = block.split("```").next().unwrap_or_default();
        if source.contains("export async function main") {
            programs.push(DocProgram {
                topic: "inlined guidance".to_owned(),
                sdk: source.to_owned(),
                module: None,
            });
        }
    }
    for program in &programs {
        let mut handle = service
            .execute(
                ExecuteRequest {
                    source: program.sdk.clone(),
                    timeout_ms: 30_000,
                    module: program.module.clone(),
                    approved_methods: None,
                },
                RunEnvironment {
                    session_id: Some(uuid::Uuid::now_v7()),
                    execution_id: Some(uuid::Uuid::now_v7()),
                    // Checked as the SDK language, as the gate's runs are.
                    sdk_language: true,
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
            "{}:\n{}\n{outcome:?}",
            program.topic,
            program.sdk
        );
    }
    service.shutdown().await;
}
