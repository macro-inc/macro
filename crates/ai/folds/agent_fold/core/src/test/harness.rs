use crate::harness::{HarnessReader, claude_code, command_from_raw_input, generic};
use crate::model::{Harness, ToolName};
use crate::test::util::Frame;
use agent_client_protocol::schema::v1::Meta;
use serde_json::json;

fn meta_of(value: serde_json::Value) -> Meta {
    match value {
        serde_json::Value::Object(map) => map,
        other => panic!("meta must be an object, got {other}"),
    }
}

#[test]
fn claude_code_reads_its_namespaced_tool_name() {
    let meta = meta_of(json!({"claudeCode": {"toolName": "Bash"}}));
    assert_eq!(claude_code::tool_name(Some(&meta)), Some("Bash".to_owned()));
    let frame = Frame::new().meta(json!({"claudeCode": {"toolName": "Bash"}}));
    assert_eq!(
        claude_code::ClaudeCode.reported_tool_name(&frame.view()),
        Some(ToolName::native("Bash"))
    );

    let mcp = Frame::new().meta(json!({"claudeCode": {"toolName": "mcp__macro__ReadContent"}}));
    assert_eq!(
        claude_code::ClaudeCode.reported_tool_name(&mcp.view()),
        Some(ToolName::Mcp {
            server: "macro".to_owned(),
            tool: "ReadContent".to_owned(),
        })
    );
}

#[test]
fn macro_inmem_reads_its_namespaced_tool_name() {
    let frame = Frame::new().meta(json!({"macro": {"toolName": "ReadContent"}}));
    assert_eq!(
        Harness::Macro.reader().reported_tool_name(&frame.view()),
        Some(ToolName::native("ReadContent"))
    );
    // Another harness's namespace is not this one's.
    let other = Frame::new().meta(json!({"claudeCode": {"toolName": "Bash"}}));
    assert_eq!(
        Harness::Macro.reader().reported_tool_name(&other.view()),
        None
    );
}

/// Terminal output is a client extension every harness writes the same way,
/// so the generic reader answers it for a harness the fold does not know.
#[test]
fn terminal_output_and_exit_are_read_for_any_harness() {
    let frame = Frame::new().meta(json!({
        "terminal_output": {"terminal_id": "t1", "data": "\u{1b}[0mhello"},
        "terminal_exit": {"terminal_id": "t1", "exit_code": 2, "signal": null},
    }));
    for harness in [Harness::Unknown, Harness::ClaudeCode, Harness::Macro] {
        let reader = harness.reader();
        assert_eq!(
            reader.terminal_output(&frame.view()),
            Some("\u{1b}[0mhello".to_owned()),
            "{harness:?}"
        );
        assert_eq!(
            reader.terminal_exit_code(&frame.view()),
            Some(2),
            "{harness:?}"
        );
    }
}

/// Missing keys, misshapen values, and absent meta all mean "no information".
#[test]
fn tolerates_absence_and_noise() {
    let reader = Harness::ClaudeCode.reader();
    let empty = Frame::new();
    assert_eq!(reader.reported_tool_name(&empty.view()), None);
    assert_eq!(generic::terminal_output(&empty.view()), None);
    assert_eq!(generic::terminal_exit_code(&empty.view()), None);

    let noise = Frame::new().meta(json!({
        "claudeCode": "not an object",
        "terminal_output": {"data": 7},
        "terminal_exit": {"exit_code": "zero"},
    }));
    assert_eq!(reader.reported_tool_name(&noise.view()), None);
    assert_eq!(generic::terminal_output(&noise.view()), None);
    assert_eq!(generic::terminal_exit_code(&noise.view()), None);
}

#[test]
fn reads_a_command_from_raw_input() {
    let input = json!({"command": "ls -la", "description": "list"});
    assert_eq!(
        command_from_raw_input(Some(&input)),
        Some("ls -la".to_owned())
    );
    assert_eq!(command_from_raw_input(Some(&json!({}))), None);
    assert_eq!(command_from_raw_input(None), None);
}

#[test]
fn recognizes_harnesses_from_their_announced_names() {
    let cases = [
        ("@agentclientprotocol/claude-agent-acp", Harness::ClaudeCode),
        ("Claude Agent", Harness::ClaudeCode),
        ("claude-code", Harness::ClaudeCode),
        ("macrod-herdr-claude", Harness::ClaudeCode),
        ("macrod-herdr-claude-code", Harness::ClaudeCode),
        ("macrod-mcp-claude", Harness::ClaudeCode),
        ("OpenCode", Harness::OpenCode),
        ("macrod-herdr-opencode", Harness::OpenCode),
        ("codex-acp", Harness::Codex),
        ("codex_acp", Harness::Codex),
        ("codex", Harness::Codex),
        ("macrod-herdr-codex", Harness::Codex),
        ("macrod-mcp-codex", Harness::Codex),
        ("cursor-acp", Harness::Cursor),
        ("macrod-herdr-cursor", Harness::Cursor),
        ("macro-inmem", Harness::Macro),
        ("macro_inmem", Harness::Macro),
        ("macro", Harness::Macro),
        ("Macro Agent", Harness::Macro),
        ("macrod", Harness::Macrod),
        ("macrod-herdr", Harness::Macrod),
        ("macrod-adopted", Harness::Macrod),
        ("macrod-mcp", Harness::Macrod),
        ("hermes-agent", Harness::Hermes),
        ("openclaw", Harness::OpenClaw),
        ("zed", Harness::Unknown),
        ("", Harness::Unknown),
    ];
    for (name, expected) in cases {
        assert_eq!(Harness::from_agent_info(name), expected, "{name:?}");
        if expected != Harness::Unknown {
            assert!(
                expected.reader().announces(name),
                "{expected:?} claims {name:?}"
            );
        }
        assert!(
            !Harness::Unknown.reader().announces(name),
            "Unknown is what is left, never a match"
        );
    }
    for macrod_name in ["macrod", "macrod-herdr", "macrod-adopted", "macrod-mcp"] {
        assert!(
            !Harness::Macro.reader().announces(macrod_name),
            "in-process Macro reader must never claim {macrod_name:?}"
        );
    }
}

#[test]
fn macrod_reader_delegates_wrapped_frames_and_keeps_native_tools_as_harness() {
    let reader = Harness::Macrod.reader();

    let claude_bash = Frame::new()
        .title("Run cargo test")
        .meta(json!({"claudeCode": {"toolName": "Bash"}}));
    let bash_name = crate::harness::tool_name(reader, &claude_bash.view());
    assert_eq!(bash_name, ToolName::native("Bash"));
    assert_eq!(
        crate::harness::tool_shape(reader, &bash_name, &claude_bash.view()),
        crate::harness::ToolShape::Harness,
        "native CLI tools through macrod must not be misclassified as Macro native tools"
    );

    let claude_mcp =
        Frame::new().meta(json!({"claudeCode": {"toolName": "mcp__macro__ReadContent"}}));
    assert_eq!(
        reader.reported_tool_name(&claude_mcp.view()),
        Some(ToolName::Mcp {
            server: "macro".to_owned(),
            tool: "ReadContent".to_owned(),
        })
    );

    let codex_mcp = Frame::new()
        .title("mcp.macro.ReadContent")
        .meta(json!({"is_mcp_tool_call": true}));
    assert_eq!(
        reader.reported_tool_name(&codex_mcp.view()),
        Some(ToolName::Mcp {
            server: "macro".to_owned(),
            tool: "ReadContent".to_owned(),
        })
    );

    // An anonymous frame stays neutral and is never sniffed as Macrod.
    let anonymous = Frame::new().title("Run ls");
    assert_eq!(Harness::sniff(&anonymous.view()), None);
    assert!(!reader.wrote(&anonymous.view()));

    // Before frame refinement, Macrod still recognizes shared, Codex, and
    // Claude Code elicitation companion markers so "Other" boxes collapse.
    let shared = json!({
        "type": "string",
        "_meta": {"_askUserQuestionCustomAnswer": {"questionId": "q0", "isCustomAnswer": true}}
    });
    let codex_marked = json!({
        "type": "string",
        "_meta": {"codex": {"questionId": "q1", "isOtherAnswer": true}}
    });
    let codex_suffix = json!({"type": "string", "title": "Other"});
    let claude_suffix = json!({"type": "string", "title": "Other"});
    assert_eq!(
        reader.custom_answer_for("x", &shared),
        Some("q0".to_owned())
    );
    assert_eq!(
        reader.custom_answer_for("q1__other", &codex_marked),
        Some("q1".to_owned())
    );
    assert_eq!(
        reader.custom_answer_for("q2__other", &codex_suffix),
        Some("q2".to_owned())
    );
    assert_eq!(
        reader.custom_answer_for("q3_custom", &claude_suffix),
        Some("q3".to_owned())
    );
}

#[test]
fn macrod_refines_from_tool_frames_and_does_not_downgrade_on_reconnect() {
    let claude_frame = Frame::new().meta(json!({"claudeCode": {"toolName": "Bash"}}));
    let codex_frame =
        Frame::new().meta(json!({"codex": {"collaboration": {"tool": "spawnAgent"}}}));
    let macro_frame = Frame::new().meta(json!({"macro": {"toolName": "ReadContent"}}));
    let anonymous = Frame::new().title("Run ls");

    let harness = Harness::Unknown.apply_announcement("macrod-herdr");
    assert_eq!(harness, Harness::Macrod);
    assert!(harness.can_refine_from_frame());

    // Anonymous frame keeps Macrod (does not collapse to Unknown).
    assert_eq!(
        harness.refine_from_frame(&anonymous.view()),
        Harness::Macrod
    );
    // Macro in-process namespace never hijacks a Macrod bridge session.
    assert_eq!(
        harness.refine_from_frame(&macro_frame.view()),
        Harness::Macrod
    );

    // Claude Code tool frame refines Macrod -> ClaudeCode.
    let refined_claude = harness.refine_from_frame(&claude_frame.view());
    assert_eq!(refined_claude, Harness::ClaudeCode);
    assert!(!refined_claude.can_refine_from_frame());

    // Reconnecting with generic macrod-herdr does not downgrade ClaudeCode back to Macrod.
    assert_eq!(
        refined_claude.apply_announcement("macrod-herdr"),
        Harness::ClaudeCode
    );
    // An explicit announcement for another specific harness still replaces it.
    assert_eq!(
        refined_claude.apply_announcement("macrod-herdr-codex"),
        Harness::Codex
    );

    // Codex tool frame refines Macrod -> Codex.
    assert_eq!(
        Harness::Macrod.refine_from_frame(&codex_frame.view()),
        Harness::Codex
    );
}

#[test]
fn folds_macrod_herdr_and_adopted_sessions_accurately() {
    use crate::fold::FoldMachineImpl;
    use crate::model::{MessagePart, ToolDetail};
    use crate::ports::FoldMachine as _;
    use crate::test::util::parse_log;

    // 1. macrod-herdr wrapping Claude Code: initializes as Macrod, then refines
    //    to ClaudeCode on the first tool frame and folds Bash as a Terminal.
    let herdr_claude_log = parse_log(concat!(
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}}"#,
        "\n",
        r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","id":"init","result":{"protocolVersion":1,"agentCapabilities":{},"agentInfo":{"name":"macrod-herdr","version":"0.1.0"}}}}"#,
        "\n",
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"p1","method":"session/prompt","params":{"sessionId":"s1","prompt":[{"type":"text","text":"run tests"}]}}}"#,
        "\n",
        r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s1","update":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"Bash cargo test","kind":"execute","status":"in_progress","rawInput":{"command":"cargo test"},"_meta":{"claudeCode":{"toolName":"Bash"}}}}}}"#,
    ));
    let mut machine = FoldMachineImpl::new();
    for entry in &herdr_claude_log[..2] {
        machine.push(entry.clone());
    }
    assert_eq!(machine.metadata().harness, Harness::Macrod);
    for entry in &herdr_claude_log[2..] {
        machine.push(entry.clone());
    }
    assert_eq!(machine.metadata().harness, Harness::ClaudeCode);
    let MessagePart::ToolUse { name, detail, .. } = &machine.messages()[1].parts[0] else {
        panic!("expected ToolUse part: {:#?}", machine.messages()[1].parts);
    };
    assert_eq!(*name, ToolName::native("Bash"));
    assert!(
        matches!(detail, ToolDetail::Terminal { command: Some(cmd), .. } if cmd == "cargo test"),
        "Bash through macrod-herdr must fold as Terminal, got {detail:?}"
    );

    // 2. macrod-adopted with generic tool frames (e.g. codex_fold without _meta)
    //    stays Harness::Macrod (never Unknown, never Macro).
    let adopted_log = parse_log(concat!(
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"init","method":"initialize","params":{"protocolVersion":1,"clientCapabilities":{}}}}"#,
        "\n",
        r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","id":"init","result":{"protocolVersion":1,"agentCapabilities":{},"agentInfo":{"name":"macrod-adopted","version":"0.1.0"}}}}"#,
        "\n",
        r#"{"direction":"to_runtime","content":{"type":"acp","jsonrpc":"2.0","id":"p1","method":"session/prompt","params":{"sessionId":"adopted:0190f0f0-0000-7000-8000-000000000001","prompt":[{"type":"text","text":"status"}]}}}"#,
        "\n",
        r#"{"direction":"to_server","content":{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{"sessionId":"adopted:0190f0f0-0000-7000-8000-000000000001","update":{"sessionUpdate":"tool_call","toolCallId":"c1","title":"Run git status","kind":"execute","status":"completed","rawInput":{"command":"git status"}}}}}"#,
    ));
    let mut adopted = FoldMachineImpl::new();
    for entry in adopted_log {
        adopted.push(entry);
    }
    assert_eq!(adopted.metadata().harness, Harness::Macrod);
    let MessagePart::ToolUse { detail, .. } = &adopted.messages()[1].parts[0] else {
        panic!("expected ToolUse part: {:#?}", adopted.messages()[1].parts);
    };
    assert!(
        matches!(detail, ToolDetail::Terminal { command: Some(cmd), .. } if cmd == "git status"),
        "Command through macrod-adopted must fold as Terminal, got {detail:?}"
    );
}

#[test]
fn sniffs_a_harness_from_the_frames_it_wrote() {
    let claude =
        Frame::new().meta(json!({"claudeCode": {"toolName": "Bash"}, "terminal_output": {}}));
    assert_eq!(Harness::sniff(&claude.view()), Some(Harness::ClaudeCode));
    let macro_ = Frame::new().meta(json!({"macro": {"toolName": "ReadContent"}}));
    assert_eq!(Harness::sniff(&macro_.view()), Some(Harness::Macro));
    let anonymous = Frame::new().meta(json!({"terminal_output": {"data": "x"}}));
    assert_eq!(Harness::sniff(&anonymous.view()), None);
    assert_eq!(Harness::sniff(&Frame::new().view()), None);
}

/// Every harness resolves to a reader, and the unknown one reads generically
/// and claims nothing.
#[test]
fn every_harness_has_a_reader() {
    for harness in [
        Harness::ClaudeCode,
        Harness::OpenCode,
        Harness::Codex,
        Harness::Cursor,
        Harness::Macro,
        Harness::Macrod,
        Harness::Hermes,
        Harness::OpenClaw,
        Harness::Unknown,
    ] {
        let _ = harness.reader();
    }
    let frame = Frame::new().meta(json!({"claudeCode": {}, "macro": {}, "codex": {}}));
    assert!(!Harness::Unknown.reader().wrote(&frame.view()));
}
