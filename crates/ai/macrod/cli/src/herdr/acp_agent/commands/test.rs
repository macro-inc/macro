use super::super::TuiAgent;
use super::*;
use agent_fold_core::fold::FoldMachineImpl;
use agent_fold_core::ports::FoldMachine as _;
use {agent_fold_core::log::AgentSessionId, agent_fold_core::log::AgentSessionLog};

#[test]
fn advertised_commands_reach_macro_metadata_for_each_provider() {
    for (kind, expected) in [
        (TuiAgent::Claude, vec!["compact", "init", "fast", "effort"]),
        (
            TuiAgent::Codex,
            vec!["compact", "init", "fast", "ultrafast", "effort", "model"],
        ),
    ] {
        let mut fold = FoldMachineImpl::new();
        fold.push(AgentSessionLog {
            agent_session_id: AgentSessionId::new(),
            user_id: None,
            content: serde_json::from_value(json!({
                "direction": "to_server",
                "content": {
                    "type": "acp", "jsonrpc": "2.0", "method": "session/update",
                    "params": {"sessionId": "test", "update": available(kind.adapter())},
                },
            }))
            .unwrap(),
            logged_at: None,
        });
        let names: Vec<_> = fold
            .metadata()
            .available_commands
            .iter()
            .map(|command| command.name.as_str())
            .collect();
        assert_eq!(names, expected);
        assert!(!names.contains(&"resume"));
        assert!(!names.contains(&"new"));
        assert!(!names.contains(&"fork"));
    }
}

#[test]
fn only_standalone_provider_controls_complete_on_delivery() {
    for (kind, text) in [
        (TuiAgent::Claude, "/fast"),
        (TuiAgent::Claude, " /fast on "),
        (TuiAgent::Claude, "/fast off"),
        (TuiAgent::Codex, "/fast"),
        (TuiAgent::Codex, "/ultrafast"),
        (TuiAgent::Claude, "/effort"),
        (TuiAgent::Claude, "/effort low"),
        (TuiAgent::Claude, "/effort medium"),
        (TuiAgent::Claude, "/effort high"),
        (TuiAgent::Claude, "/effort xhigh"),
        (TuiAgent::Claude, "/effort max"),
        (TuiAgent::Claude, "/effort auto"),
        (TuiAgent::Claude, "/effort status"),
        (TuiAgent::Codex, "/model"),
    ] {
        assert_eq!(native_control(kind.adapter(), text), Some(text.trim()));
    }
    for kind in [TuiAgent::Claude, TuiAgent::Codex] {
        for text in [
            "",
            "hi",
            "/compact",
            "/init",
            "/custom-skill",
            "/fastest",
            "explain /fast",
            "/fast explain this",
            "/fast\nfix the bug",
            "/fast\roff",
            "/effort high explain this",
            "/effort\nfix the bug",
            "/effortful",
        ] {
            assert_eq!(
                native_control(kind.adapter(), text),
                None,
                "{kind:?}: {text:?}"
            );
        }
    }
    assert_eq!(
        native_control(TuiAgent::Claude.adapter(), "/ultrafast"),
        None
    );
    assert_eq!(
        native_control(TuiAgent::Claude.adapter(), "/fast on extra"),
        None
    );
    assert_eq!(native_control(TuiAgent::Codex.adapter(), "/fast on"), None);
    assert_eq!(
        native_control(TuiAgent::Claude.adapter(), "/effort invalid"),
        None
    );
    assert_eq!(
        native_control(TuiAgent::Codex.adapter(), "/effort high"),
        None
    );
    assert_eq!(
        native_control(TuiAgent::Codex.adapter(), "/model extra"),
        None
    );
}
