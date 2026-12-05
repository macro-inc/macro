//! The language docs a permissions turn reads: what discovery serves, that
//! no flag-on text tells the agent to write the TypeScript of a flag-off
//! turn, and that every whole program in them runs through the checks a
//! real `sdk` goes through.

use super::super::*;
use crate::inbound::toolset::session_toolset;
use macro_user_id::user_id::MacroUserIdStr;
use tokio_util::sync::CancellationToken;

/// A whole program in a guide, with the module it calls, as an agent would
/// send them: each `typescript` block that exports `main`, with the `ts`
/// block (module code) just before it, if any.
pub(super) struct DocProgram {
    pub topic: &'static str,
    pub sdk: String,
    pub module: Option<String>,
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

/// Every whole program the permissions turn's guides carry.
pub(super) fn doc_programs() -> Vec<DocProgram> {
    let mut programs = Vec::new();
    let guides = LanguageTopic::ALL
        .iter()
        .map(|topic| (format!("{topic:?}"), topic.markdown()))
        .chain([("ExecuteCode".to_owned(), EXECUTE_CODE)]);
    for (topic, markdown) in guides {
        let topic: &'static str = Box::leak(topic.into_boxed_str());
        let mut module = None;
        for (info, body) in blocks(markdown) {
            match info {
                "ts" => module = Some(body.to_owned()),
                "typescript" if body.contains("export async function main") => {
                    programs.push(DocProgram {
                        topic,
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

#[test]
fn the_guides_carry_whole_programs_and_fence_module_code_apart() {
    let programs = doc_programs();
    assert!(programs.len() >= 15, "{}", programs.len());
    for topic in ["Language", "Errors", "Module", "Examples", "Search", "Ai"] {
        assert!(
            programs.iter().any(|program| program.topic == topic),
            "{topic} has no whole program"
        );
    }
    assert_eq!(
        programs
            .iter()
            .filter(|program| program.module.is_some())
            .count(),
        2
    );
    for topic in LanguageTopic::ALL {
        for (info, body) in blocks(topic.markdown()) {
            // Module code never exports main; a program is never fenced ts.
            assert!(
                !(info == "ts" && body.contains("export async function main")),
                "{topic:?}"
            );
            assert!(
                ["ts", "typescript", "text"].contains(&info),
                "{topic:?}: unexpected fence {info:?}"
            );
        }
    }
}

/// Phrases that teach a flag-off turn's TypeScript, which a permissions
/// turn's program can't use.
const TYPESCRIPT_ONLY: [&str; 12] = [
    "import {Macro}",
    "import { Macro }",
    "new Macro({",
    "Optional imports",
    "optionally import",
    "token, hosts",
    "revise:",
    "Omit it when you send revise",
    "ordinary TypeScript freely",
    "arbitrary imports",
    "templates guide",
    "\"templates\"",
];

/// Every agent-facing text of a permissions turn: the code-mode tools'
/// descriptions and schemas, the prompt addition, the overview and
/// discovery instructions, and every guide topic, with module code (fenced
/// `ts`), which may import, left out.
fn flag_on_texts() -> String {
    let tools = session_toolset(CodeModeKind::Permissions);
    let mut text = String::new();
    for tool in tools.tools.values() {
        text.push_str(&tool.description);
        text.push_str(&serde_json::to_string(&tool.input_schema).unwrap());
    }
    text.push_str(PERMISSIONS_PROMPT);
    text.push_str(OVERVIEW);
    text.push_str(DISCOVERY);
    for topic in LanguageTopic::ALL {
        for (info, body) in blocks(topic.markdown()) {
            if info != "ts" {
                text.push_str(body);
            }
        }
        let prose: String = topic.markdown().split("```").step_by(2).collect();
        text.push_str(&prose);
    }
    text
}

#[test]
fn no_flag_on_text_teaches_flag_off_typescript() {
    let text = flag_on_texts();
    for phrase in TYPESCRIPT_ONLY {
        assert!(!text.contains(phrase), "a flag-on text says {phrase:?}");
    }
    // The flag-off texts do say them: the check would catch a copied one.
    let flag_off = format!(
        "{}{}{}",
        include_str!("../../session/execute_code.md"),
        include_str!("../../session/overview.md"),
        include_str!("../../session/discovery.md"),
    );
    assert!(
        ["Optional imports", "optionally import", "\"templates\""]
            .iter()
            .all(|phrase| flag_off.contains(phrase))
    );
    for rule in [
        "no imports",
        "typed with its class",
        "end every statement with ;",
        "DescribeCodeTools topics language, errors, module and examples",
    ] {
        assert!(
            EXECUTE_CODE.contains(rule),
            "ExecuteCode's description lacks {rule:?}"
        );
    }
    assert!(PERMISSIONS_PROMPT.contains("Macro's SDK language"));
}

#[test]
fn the_search_topic_carries_its_program_in_the_language() {
    let guide = LanguageTopic::Search.markdown();
    assert!(guide.contains(SEARCH_EXAMPLE));
    assert!(!guide.contains("' in "));
    assert!(guide.starts_with(&search_guide()[..200]));
    // The SDK's guidance has exactly one program; it is the one swapped.
    assert_eq!(search_guide().matches("```typescript\n").count(), 1);
    assert_eq!(guide.matches("```typescript\n").count(), 1);
    assert!(search_guide().contains(search_program().unwrap()));
}

#[test]
fn guidance_reads_in_the_language() {
    use crate::domain::{GuideHost, inline_guides};
    // A prompt that inlines the SDK's guidance loses its SDK type imports
    // (the compose-routines skill has one), and nothing else.
    let inline = inline_guides(GuideHost::Code);
    assert!(inline.lines().any(imports_sdk_types));
    let read = in_language(inline);
    assert!(!read.lines().any(imports_sdk_types));
    assert!(!read.contains("from '@macro-inc/sdk'"));
    assert_eq!(
        read.len(),
        inline.len()
            - inline
                .split_inclusive('\n')
                .filter(|line| imports_sdk_types(line))
                .map(str::len)
                .sum::<usize>()
    );
    let search = format!("before\n{}after", search_program().unwrap());
    assert_eq!(
        in_language(&search),
        format!("before\n{SEARCH_EXAMPLE}after")
    );
    assert_eq!(in_language("plain text"), "plain text");
}

async fn describe(
    tool: LanguageDescribeCodeTools,
) -> Result<LanguageToolsDescription, CodeModeError> {
    let user = MacroUserIdStr::parse_from_str("macro|fixture@example.com").unwrap();
    tool.describe(
        crate::inbound::toolset::CodeHost::Session,
        &user,
        None,
        &CancellationToken::new(),
    )
    .await
}

#[tokio::test]
async fn discovery_serves_the_language_overview_and_the_named_topics() {
    let catalog = describe(LanguageDescribeCodeTools {
        task: None,
        names: Vec::new(),
        topics: Vec::new(),
    })
    .await
    .unwrap();
    assert_eq!(catalog.sdk_guide, OVERVIEW);
    assert_eq!(catalog.instructions, DISCOVERY);
    assert!(catalog.guides.is_empty());
    assert!(catalog.tools.len() > 15);
    assert!(catalog.tools.iter().all(|doc| doc.index.is_none()));

    let guides = describe(LanguageDescribeCodeTools {
        task: None,
        names: Vec::new(),
        topics: vec![LanguageTopic::Language, LanguageTopic::Errors],
    })
    .await
    .unwrap();
    assert!(guides.tools.is_empty());
    assert_eq!(
        guides
            .guides
            .iter()
            .map(|guide| guide.topic)
            .collect::<Vec<_>>(),
        [LanguageTopic::Language, LanguageTopic::Errors]
    );
    assert_eq!(guides.guides[1].markdown, LanguageTopic::Errors.markdown());

    let search = describe(LanguageDescribeCodeTools {
        task: None,
        names: vec!["search".into(), "tasks".into()],
        topics: Vec::new(),
    })
    .await
    .unwrap();
    assert_eq!(search.tools.len(), 2);
    assert!(
        search.tools[0]
            .guide
            .as_deref()
            .unwrap()
            .contains(SEARCH_EXAMPLE)
    );
    assert!(search.tools[0].index.is_some());

    assert!(
        describe(LanguageDescribeCodeTools {
            task: None,
            names: vec!["tasks".into(); 6],
            topics: Vec::new(),
        })
        .await
        .is_err()
    );
    assert!(
        describe(LanguageDescribeCodeTools {
            task: None,
            names: vec!["nope".into()],
            topics: Vec::new(),
        })
        .await
        .is_err()
    );
}

#[test]
fn discovery_lists_the_language_topics() {
    let tools = session_toolset(CodeModeKind::Permissions);
    let describe = &tools.tools["DescribeCodeTools"];
    let schema = serde_json::to_string(&describe.input_schema).unwrap();
    for topic in ["language", "errors", "module", "examples", "search", "ai"] {
        assert!(schema.contains(&format!("\"{topic}\"")), "{topic}");
    }
    assert!(!schema.contains("\"templates\""));
    assert!(describe.description.contains("Macro's SDK language"));
}

/// Answers every run with success, so the type check is all that stands
/// between a documented program and success.
struct Accepts;

#[async_trait::async_trait]
impl code_execution::domain::CodeRunner for Accepts {
    async fn run(
        &self,
        _job: code_execution::domain::ExecutionJob,
        _events: &mut code_execution::domain::EventSink,
        _cancellation: CancellationToken,
    ) -> code_execution::domain::Outcome {
        code_execution::domain::Outcome::Succeeded {
            value: serde_json::Value::Null,
        }
    }
}

/// After the analyzer, a permissions program is type-checked against the
/// SDK as a session program is; every documented program passes, with its
/// module when it has one.
#[tokio::test]
#[ignore = "requires pinned Deno runtime"]
async fn every_language_example_type_checks() {
    use code_execution::domain::{
        EventKind, ExecuteRequest, ExecutionService, Limits, Outcome, RunEnvironment,
    };

    let root = tempfile::tempdir().unwrap();
    let binary = tokio::process::Command::new("which")
        .arg("deno")
        .output()
        .await
        .unwrap();
    assert!(binary.status.success(), "Deno 2.9.6 must be on PATH");
    let checker = code_execution::outbound::deno::check::DenoChecker::new(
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
    let inlined =
        super::super::in_language(crate::domain::inline_guides(crate::domain::GuideHost::Code));
    for block in inlined.split("```typescript\n").skip(1) {
        let source = block.split("```").next().unwrap_or_default();
        if source.contains("export async function main") {
            programs.push(DocProgram {
                topic: "inlined guidance",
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
