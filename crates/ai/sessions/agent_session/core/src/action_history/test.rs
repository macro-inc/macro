use super::*;
use crate::model::AgentSessionId;

#[test]
fn an_empty_prompt_still_proves_delivery() {
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let log = format!(
        r#"{{"direction":"to_runtime","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","method":"session/prompt","params":{{"sessionId":"s1","prompt":[]}}}}}}"#
    );
    let entries = agent_fold_core::testing::parse_log_as(session, &log)
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect();
    assert_eq!(
        recorded_action(entries, action),
        Some(RecordedAction::Running {
            turn: TurnId(0),
            actor: Some(
                macro_user_id::user_id::MacroUserIdStr::try_from_email("eric@example.com").unwrap(),
            ),
        })
    );
}

#[test]
fn an_empty_prompt_recovers_its_completed_answer() {
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let log = agent_fold_core::testing::TURN
        .replace("prompt-1", &action.to_string())
        .replace("list the examples and write a file", "");
    let entries = agent_fold_core::testing::parse_log_as(session, &log)
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect();
    assert_eq!(
        recorded_action(entries, action),
        Some(RecordedAction::Finished {
            notification_noop: false,
            turn: TurnId(0),
            stop: StopReason::EndTurn,
            last_text: Some("Done.".into()),
        })
    );
}

/// A runtime that dropped mid-turn is sent the prompt again once it is back.
/// That resent prompt is running: reading it as still interrupted had the
/// harness send it again on every reconcile, and the runtime answered each.
#[test]
fn a_prompt_resent_after_a_disconnect_is_running_again() {
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let prompt = format!(
        r#"{{"direction":"to_runtime","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","method":"session/prompt","params":{{"sessionId":"s1","prompt":[]}}}}}}"#
    );
    let disconnected =
        r#"{"direction":"to_server","content":{"type":"event","event":"disconnected"}}"#;
    let parse = |log: &str| -> Vec<StoredAgentSessionLog> {
        agent_fold_core::testing::parse_log_as(session, log)
            .into_iter()
            .map(|entry| StoredAgentSessionLog {
                id: macro_uuid::generate_uuid_v7(),
                created_at: chrono::Utc::now(),
                entry,
            })
            .collect()
    };
    assert!(matches!(
        recorded_action(parse(&format!("{prompt}\n{disconnected}")), action),
        Some(RecordedAction::Interrupted { .. })
    ));
    assert!(matches!(
        recorded_action(
            parse(&format!("{prompt}\n{disconnected}\n{prompt}")),
            action
        ),
        Some(RecordedAction::Running { .. })
    ));
    assert!(matches!(
        recorded_action(
            parse(&format!(
                "{prompt}\n{disconnected}\n{prompt}\n{disconnected}"
            )),
            action
        ),
        Some(RecordedAction::Interrupted { .. })
    ));
}

/// Each turn up to the one asked about, oldest first: who prompted it,
/// whether it was a system turn, and the prose it ended with. Later turns
/// are left out.
#[test]
fn recorded_turns_reads_each_turn_through_the_action() {
    let session = AgentSessionId::new();
    let [first, second, third] = [(); 3].map(|()| AgentActionId::mint());
    let prompt = |action: AgentActionId| {
        format!(
            r#"{{"direction":"to_runtime","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","method":"session/prompt","params":{{"sessionId":"s1","prompt":[{{"type":"text","text":"hi"}}]}}}}}}"#
        )
    };
    let answer = |action: AgentActionId, text: &str| {
        format!(
            r#"{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","method":"session/update","params":{{"sessionId":"s1","update":{{"sessionUpdate":"agent_message_chunk","content":{{"type":"text","text":"{text}"}}}}}}}}}}
{{"direction":"to_server","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","result":{{"stopReason":"end_turn"}}}}}}"#
        )
    };
    let log = [
        prompt(first),
        answer(first, "Connect it below."),
        prompt(second),
        answer(second, "Done."),
        prompt(third),
        answer(third, "Later."),
    ]
    .join("\n");
    let other =
        macro_user_id::user_id::MacroUserIdStr::try_from_email("other@example.com").unwrap();
    let entries = agent_fold_core::testing::parse_log_as(session, &log)
        .into_iter()
        .map(|mut entry| {
            if is_prompt(&entry, second) {
                entry.user_id = Some(other.clone());
            }
            StoredAgentSessionLog {
                id: macro_uuid::generate_uuid_v7(),
                created_at: chrono::Utc::now(),
                entry,
            }
        })
        .collect();
    let owner = macro_user_id::user_id::MacroUserIdStr::try_from_email("eric@example.com").unwrap();
    assert_eq!(
        recorded_turns(entries, second),
        vec![
            RecordedTurn {
                action: first,
                actor: Some(owner),
                system: false,
                notifications: Vec::new(),
                last_text: Some("Connect it below.".into()),
            },
            RecordedTurn {
                action: second,
                actor: Some(other),
                system: false,
                notifications: Vec::new(),
                last_text: Some("Done.".into()),
            },
        ]
    );
}

#[test]
fn recorded_turns_is_empty_for_an_action_never_prompted() {
    let session = AgentSessionId::new();
    let entries = agent_fold_core::testing::parse_log_as(session, agent_fold_core::testing::TURN)
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect();
    assert!(recorded_turns(entries, AgentActionId::mint()).is_empty());
}

/// A system turn's prompt is logged as a notification: it reads as a system
/// turn whoever the log names beside it.
#[test]
fn recorded_turns_marks_a_notification_prompt_as_a_system_turn() {
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let log = format!(
        r#"{{"direction":"to_runtime","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","method":"session/prompt","params":{{"sessionId":"s1","prompt":[]}}}}}}"#
    );
    let owner = macro_user_id::user_id::MacroUserIdStr::try_from_email("eric@example.com").unwrap();
    let entries = agent_fold_core::testing::parse_log_as(session, &log)
        .into_iter()
        .map(|mut entry| {
            entry.user_id = Some(owner.clone());
            if let Message::ToRuntime(prompt) = entry.content {
                entry.content = Message::Notification(prompt);
            }
            StoredAgentSessionLog {
                id: macro_uuid::generate_uuid_v7(),
                created_at: chrono::Utc::now(),
                entry,
            }
        })
        .collect();
    assert_eq!(
        recorded_turns(entries, action),
        vec![RecordedTurn {
            action,
            actor: Some(owner),
            system: true,
            notifications: Vec::new(),
            last_text: None,
        }]
    );
}

/// A system turn's prompt keeps the events the harness attached to it, so a
/// reader can tell which events woke it and who decided them.
#[test]
fn recorded_turns_reads_the_events_a_system_turn_carried() {
    use agent_runtime_protocol_core::notification::{
        DecisionOutcome, DecisionVia, NotificationEvent, NotificationInput, ReviewOutcome,
    };
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let decided = Notification {
        id: macro_uuid::generate_uuid_v7(),
        created_at: "2026-12-03T00:00:00Z".into(),
        event: NotificationEvent::ReviewDecided {
            review: macro_uuid::Uuid::from_u128(0x019a0000_0000_7000_8000_000000000001),
            outcome: ReviewOutcome {
                outcome: DecisionOutcome::Approved,
                by: "macro|owner@example.com".into(),
                via: DecisionVia::Card,
                items: Vec::new(),
            },
        },
    };
    let input = NotificationInput {
        notifications: vec![decided.clone()],
        system_turn: true,
    };
    let prompt = serde_json::json!({
        "direction": "to_runtime",
        "content": {
            "type": "acp",
            "jsonrpc": "2.0",
            "id": action.to_string(),
            "method": "session/prompt",
            "params": {
                "sessionId": "s1",
                "prompt": [{"type": "text", "text": "<m-notification/>"}],
                "_meta": {
                    agent_runtime_protocol_core::notification::NOTIFICATIONS_META: input
                }
            }
        }
    });
    let entries = agent_fold_core::testing::parse_log_as(session, &prompt.to_string())
        .into_iter()
        .map(|mut entry| {
            entry.user_id = None;
            if let Message::ToRuntime(prompt) = entry.content {
                entry.content = Message::Notification(prompt);
            }
            StoredAgentSessionLog {
                id: macro_uuid::generate_uuid_v7(),
                created_at: chrono::Utc::now(),
                entry,
            }
        })
        .collect();
    assert_eq!(
        recorded_turns(entries, action),
        vec![RecordedTurn {
            action,
            actor: None,
            system: true,
            notifications: vec![decided],
            last_text: None,
        }]
    );
}

/// A prompt resent after a failed delivery and a reconnect answers in the turn
/// its first send opened, the same turn the fold shows its reply in.
#[test]
fn a_resent_prompt_runs_in_its_first_sends_turn() {
    let session = AgentSessionId::new();
    let action = AgentActionId::mint();
    let prompt = format!(
        r#"{{"direction":"to_runtime","content":{{"type":"acp","jsonrpc":"2.0","id":"{action}","method":"session/prompt","params":{{"sessionId":"s1","prompt":[{{"type":"text","text":"hello"}}]}}}}}}"#
    );
    let log = format!(
        "{prompt}\n{}\n{}\n{prompt}",
        r#"{"direction":"to_server","content":{"type":"event","event":"disconnected"}}"#,
        r#"{"direction":"to_server","content":{"type":"event","event":"acp_ready"}}"#,
    );
    let entries = agent_fold_core::testing::parse_log_as(session, &log)
        .into_iter()
        .map(|entry| StoredAgentSessionLog {
            id: macro_uuid::generate_uuid_v7(),
            created_at: chrono::Utc::now(),
            entry,
        })
        .collect();
    assert!(matches!(
        recorded_action(entries, action),
        Some(RecordedAction::Running {
            turn: TurnId(0),
            ..
        })
    ));
}
