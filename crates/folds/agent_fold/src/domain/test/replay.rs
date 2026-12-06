//! Transactional load semantics shared by server and browser folds.
use super::util::{TURN, parse_log};
use crate::domain::fold::{FoldMachineImpl, fold};
use crate::domain::log::{AgentSessionId, AgentSessionLog};
use crate::domain::model::{FoldEvent, FoldedMessage, MessagePart};
use crate::domain::ports::FoldMachine;
use serde_json::{Value, json};

fn frame(direction: &str, body: Value) -> AgentSessionLog {
    let mut content = body;
    content["type"] = json!("acp");
    content["jsonrpc"] = json!("2.0");
    parse_log(&json!({"direction":direction,"content":content}).to_string())
        .pop()
        .unwrap()
}
fn request(method: &str, id: Value) -> AgentSessionLog {
    frame(
        "to_runtime",
        json!({"id":id,"method":method,"params":{"sessionId":"s","cwd":"/","mcpServers":[]}}),
    )
}
fn result(id: Value) -> AgentSessionLog {
    frame("to_server", json!({"id":id,"result":{}}))
}
fn update(kind: &str, text: &str) -> AgentSessionLog {
    frame(
        "to_server",
        json!({"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":kind,"content":{"type":"text","text":text}}}}),
    )
}
fn event(name: &str) -> AgentSessionLog {
    parse_log(&json!({"direction":"to_server","content":{"type":"event","event":name}}).to_string())
        .pop()
        .unwrap()
}
fn replay(id: Value) -> Vec<AgentSessionLog> {
    vec![
        request("initialize", json!(0)),
        result(json!(0)),
        request("session/load", id.clone()),
        update("user_message_chunk", "question"),
        update("user_message_chunk", " one"),
        update("agent_thought_chunk", "thinking"),
        update("agent_message_chunk", "answer one"),
        update("user_message_chunk", "question two"),
        update("agent_message_chunk", "answer two"),
        result(id),
    ]
}
fn apply(visible: &mut Vec<FoldedMessage>, event: FoldEvent<'_>) {
    match event {
        FoldEvent::MessagesReplaced(messages) => *visible = messages.into_owned(),
        FoldEvent::NewMessage(message) => visible.push(message.into_owned()),
        FoldEvent::MessageUpdate(message) => {
            let at = visible
                .iter()
                .position(|old| old.id() == message.id())
                .unwrap();
            visible[at] = message.into_owned();
        }
        FoldEvent::MetadataUpdated(_) => {}
    }
}
#[test]
fn repeated_loads_replace_and_every_incremental_prefix_matches_batch() {
    let mut log: Vec<_> = parse_log(TURN).into_iter().collect();
    let boundary = log.len();
    log.extend(replay(json!(1)));
    log.extend(replay(json!(1)));
    let mut machine = FoldMachineImpl::new();
    let mut visible = vec![];
    let mut replacements = 0;
    for (i, entry) in log.iter().enumerate() {
        for event in machine.push(entry.clone()) {
            replacements += usize::from(matches!(event, FoldEvent::MessagesReplaced(_)));
            apply(&mut visible, event.into_owned());
        }
        assert_eq!(visible, machine.messages());
        assert_eq!(visible, fold(log[..=i].iter().cloned()));
    }
    assert_eq!(replacements, 2);
    assert_eq!(visible, fold(log[boundary..].iter().cloned()));
    assert_eq!(visible.len(), 4);
    assert_eq!(
        visible[0].parts.first(),
        Some(&MessagePart::Text {
            text: "question one".into()
        })
    );
    assert!(visible[1].stop.is_some());
    assert!(visible[3].stop.is_none());
    assert_eq!(machine.next_turn_id().0, 2);
}
#[test]
fn incomplete_failed_and_disconnected_loads_preserve_committed_history() {
    let old: Vec<_> = parse_log(TURN).into_iter().collect();
    for ending in [
        None,
        Some(frame(
            "to_server",
            json!({"id":1,"error":{"code":-32603,"message":"failed"}}),
        )),
        Some(event("disconnected")),
        Some(event("acp_ready")),
        Some(request("initialize", json!(0))),
    ] {
        let mut log = old.clone();
        let mut candidate = replay(json!(1));
        candidate.pop();
        log.extend(candidate);
        if let Some(ending) = ending {
            log.push(ending);
        }
        assert_eq!(fold(log), fold(old.clone()));
    }
}
#[test]
fn initialization_new_and_resume_do_not_replace_history() {
    for method in ["initialize", "session/new", "session/resume"] {
        let mut log: Vec<_> = parse_log(TURN).into_iter().collect();
        let old = fold(log.clone());
        log.extend([request(method, json!(42)), result(json!(42))]);
        assert_eq!(fold(log), old);
    }
}
#[test]
fn response_correlation_is_scoped_to_direction_session_and_connection() {
    let mut machine = FoldMachineImpl::new();
    for entry in parse_log(TURN) {
        machine.push(entry);
    }
    let old = machine.messages().to_vec();
    machine.push(request("session/load", json!(7)));
    machine.push(update("agent_message_chunk", "hidden"));
    let mut other = result(json!(7));
    other.agent_session_id = AgentSessionId::TEST_B;
    assert!(machine.push(other).is_empty());
    assert!(
        machine
            .push(frame("to_runtime", json!({"id":7,"result":{}})))
            .is_empty()
    );
    assert!(machine.push(result(json!(8))).is_empty());
    assert_eq!(machine.messages(), old);
    machine.push(event("disconnected"));
    machine.push(result(json!(7)));
    machine.push(event("acp_ready"));
    machine.push(request("session/resume", json!(7)));
    machine.push(result(json!(7)));
    assert_eq!(machine.messages(), old);
    // Reusing an ID on a fresh connection commits only the new candidate.
    machine.push(request("session/load", json!(7)));
    machine.push(update("agent_message_chunk", "fresh"));
    assert!(matches!(
        machine.push(result(json!(7)))[0],
        FoldEvent::MessagesReplaced(_)
    ));
    assert_eq!(machine.messages().len(), 1);
}
#[test]
fn foreign_acp_session_updates_do_not_enter_candidate_and_empty_load_clears_history() {
    let mut machine = FoldMachineImpl::new();
    for entry in parse_log(TURN) {
        machine.push(entry);
    }
    machine.push(request("session/load", json!(3)));
    machine.push(frame("to_server", json!({"method":"session/update","params":{"sessionId":"other","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"foreign"}}}})));
    let events = machine.push(result(json!(3)));
    assert!(matches!(&events[0], FoldEvent::MessagesReplaced(messages) if messages.is_empty()));
    assert!(machine.messages().is_empty());
}

#[test]
fn shared_browser_fixture_commits_only_completed_loads_and_keeps_tools() {
    let log = parse_log(include_str!("../../../fixtures/load_replacement.jsonl"));
    let messages = fold(log);
    let texts: Vec<_> = messages
        .iter()
        .flat_map(|message| message.parts.iter())
        .filter_map(|part| match part {
            MessagePart::Text { text } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["question", "answer", "next", "continued"]);
    assert!(
        messages
            .iter()
            .flat_map(|message| message.parts.iter())
            .any(|part| matches!(
                part,
                MessagePart::ToolUse {
                    status: crate::domain::model::ToolStatus::Completed,
                    ..
                }
            ))
    );
    assert_eq!(messages.len(), 4);
}

#[test]
fn replay_metadata_is_staged_and_replaces_old_metadata_only_on_success() {
    let info = |title| {
        frame(
            "to_server",
            json!({"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"session_info_update","title":title}}}),
        )
    };
    let mut machine = FoldMachineImpl::new();
    machine.push(info("old"));
    machine.push(request("session/load", json!(9)));
    assert!(machine.push(info("failed candidate")).is_empty());
    assert_eq!(machine.metadata().title.as_deref(), Some("old"));
    machine.push(frame(
        "to_server",
        json!({"id":9,"error":{"code":-32603,"message":"failed"}}),
    ));
    assert_eq!(machine.metadata().title.as_deref(), Some("old"));
    machine.push(request("session/load", json!(9)));
    machine.push(info("committed"));
    machine.push(result(json!(9)));
    assert_eq!(machine.metadata().title.as_deref(), Some("committed"));
    machine.push(request("session/load", json!(10)));
    machine.push(result(json!(10)));
    assert_eq!(
        machine.metadata().title,
        None,
        "old metadata does not leak into a fresh replay"
    );
}

#[test]
fn live_chunks_after_load_continue_the_last_replayed_turn() {
    let mut machine = FoldMachineImpl::new();
    for entry in replay(json!(1)) {
        machine.push(entry);
    }
    machine.push(update("agent_message_chunk", " continued"));
    assert_eq!(machine.messages().len(), 4);
    assert_eq!(machine.next_turn_id().0, 2);
    assert_eq!(
        machine.messages()[3].parts.first(),
        Some(&MessagePart::Text {
            text: "answer two continued".into()
        })
    );
}

#[test]
fn malformed_load_results_match_session_machine_rejection_and_quarantine_late_frames() {
    use agent_client_protocol::schema::v1::LoadSessionResponse;
    for malformed in [json!(null), json!(42), json!("invalid"), json!(false)] {
        assert!(serde_json::from_value::<LoadSessionResponse>(malformed.clone()).is_err());
        let mut machine = FoldMachineImpl::new();
        for entry in parse_log(TURN) {
            machine.push(entry);
        }
        let old = machine.messages().to_vec();
        machine.push(request("session/load", json!(7)));
        machine.push(update("user_message_chunk", "partial"));
        assert!(
            machine
                .push(frame("to_server", json!({"id":7,"result":malformed})))
                .is_empty()
        );
        // Neither a late chunk nor a second result can resurrect this attempt.
        assert!(
            machine
                .push(update("agent_message_chunk", "late"))
                .is_empty()
        );
        assert!(machine.push(result(json!(7))).is_empty());
        assert_eq!(machine.messages(), old);
        machine.push(request("session/load", json!(7)));
        machine.push(update("agent_message_chunk", "valid retry"));
        assert!(matches!(
            machine.push(result(json!(7)))[0],
            FoldEvent::MessagesReplaced(_)
        ));
    }
}

#[test]
fn late_replay_is_quarantined_after_failure_disconnect_and_initialization_at_every_prefix() {
    for boundary in [
        frame(
            "to_server",
            json!({"id":7,"error":{"code":-32603,"message":"failed"}}),
        ),
        event("disconnected"),
        event("acp_ready"),
        request("initialize", json!(0)),
    ] {
        let mut log = parse_log(TURN);
        let old = fold(log.clone());
        log.extend([
            request("session/load", json!(7)), update("user_message_chunk", "partial"), boundary,
            update("agent_message_chunk", "late after boundary"),
            event("acp_ready"), update("agent_message_chunk", "late after ready"),
            request("initialize", json!(0)), result(json!(0)),
            update("agent_thought_chunk", "late after init"),
            frame("to_server", json!({"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"tool_call","toolCallId":"late","title":"late tool","kind":"read","status":"pending"}}})),
            frame("to_server", json!({"method":"session/update","params":{"sessionId":"s","update":{"sessionUpdate":"session_info_update","title":"late title"}}})),
            result(json!(7)),
        ]);
        let mut machine = FoldMachineImpl::new();
        let mut visible = vec![];
        for (index, entry) in log.iter().enumerate() {
            for event in machine.push(entry.clone()) {
                apply(&mut visible, event);
            }
            assert_eq!(visible, fold(log[..=index].iter().cloned()));
        }
        assert_eq!(visible, old);
        assert_ne!(machine.metadata().title.as_deref(), Some("late title"));
        // Reuse the same request ID in the new epoch; only the new replay commits.
        machine.push(request("session/load", json!(7)));
        machine.push(update("agent_message_chunk", "fresh replay"));
        machine.push(result(json!(7)));
        assert_eq!(machine.messages().len(), 1);
    }
}

#[test]
fn quarantine_ends_only_at_a_valid_live_boundary_without_resetting_history() {
    for method in ["session/prompt", "session/new", "session/resume"] {
        let mut machine = FoldMachineImpl::new();
        for entry in parse_log(TURN) {
            machine.push(entry);
        }
        let old = machine.messages().to_vec();
        machine.push(request("session/load", json!(7)));
        machine.push(frame(
            "to_server",
            json!({"id":7,"error":{"code":-32603,"message":"failed"}}),
        ));
        machine.push(event("acp_ready"));
        machine.push(request("initialize", json!(0)));
        machine.push(result(json!(0)));
        if method == "session/prompt" {
            // An invalid or foreign-session prompt does not release quarantine.
            machine.push(request(method, json!(8)));
            machine.push(frame(
                "to_runtime",
                json!({"id":8,"method":method,"params":{"sessionId":"other","prompt":[]}}),
            ));
            assert!(
                machine
                    .push(update("agent_message_chunk", "still late"))
                    .is_empty()
            );
            machine.push(frame("to_runtime", json!({"id":8,"method":method,"params":{"sessionId":"s","prompt":[{"type":"text","text":"live prompt"}]}})));
        } else {
            machine.push(request(method, json!(8)));
            assert!(
                machine
                    .push(update("agent_message_chunk", "late before open response"))
                    .is_empty()
            );
            machine.push(frame("to_server", json!({"id":8,"result":false})));
            assert!(
                machine
                    .push(update(
                        "agent_message_chunk",
                        "late after malformed open response"
                    ))
                    .is_empty()
            );
            machine.push(request(method, json!(8)));
            assert!(machine.push(result(json!(99))).is_empty());
            let body = if method == "session/new" {
                json!({"sessionId":"s"})
            } else {
                json!({})
            };
            machine.push(frame("to_server", json!({"id":8,"result":body})));
            assert_eq!(machine.messages(), old);
        }
        assert!(
            !machine
                .push(update("agent_message_chunk", "live reply"))
                .is_empty()
        );
        assert_eq!(&machine.messages()[..old.len()], &old);
    }
}

#[test]
fn load_optional_field_fallback_matches_generic_session_machine() {
    // ACP's schema defaults malformed optional fields rather than rejecting
    // the response. The fold must not be stricter than SessionMachine.
    for body in [
        json!({}),
        json!({"configOptions":"invalid"}),
        json!({"modes":false}),
    ] {
        assert!(
            serde_json::from_value::<agent_client_protocol::schema::v1::LoadSessionResponse>(
                body.clone()
            )
            .is_ok()
        );
        let mut machine = FoldMachineImpl::new();
        machine.push(request("session/load", json!(7)));
        machine.push(update("agent_message_chunk", "replayed"));
        assert!(matches!(
            machine.push(frame("to_server", json!({"id":7,"result":body})))[0],
            FoldEvent::MessagesReplaced(_)
        ));
    }
}

#[test]
fn failed_hydration_preserves_full_history_until_empty_load() {
    let mut log = parse_log(TURN);
    let expected = fold(log.clone());
    assert!(!expected.is_empty());
    log.push(event("disconnected"));
    log.push(request("initialize", json!(0)));
    log.push(result(json!(0)));
    log.extend([
        request("initialize", json!(0)),
        result(json!(0)),
        request("session/load", json!(1)),
        update("user_message_chunk", "partial hydration"),
        update("agent_message_chunk", "must not appear"),
        frame(
            "to_server",
            json!({"id":1,"error":{"code":-32603,"message":"history unavailable"}}),
        ),
    ]);
    assert_eq!(fold(log.clone()), expected);
    // No provider identity or proprietary marker is needed, even for an empty replay.
    log.extend([
        request("initialize", json!(0)),
        result(json!(0)),
        request("session/load", json!(1)),
        result(json!(1)),
    ]);
    let mut machine = FoldMachineImpl::new();
    let mut visible = vec![];
    let mut replacements = 0;
    for (index, entry) in log.iter().enumerate() {
        for event in machine.push(entry.clone()) {
            replacements += usize::from(matches!(event, FoldEvent::MessagesReplaced(_)));
            apply(&mut visible, event.into_owned());
        }
        assert_eq!(visible, fold(log[..=index].iter().cloned()));
    }
    assert_eq!(replacements, 1);
    assert!(visible.is_empty());
}

#[test]
fn generic_terminal_facts_restore_stops_without_changing_load_success_semantics() {
    use crate::domain::model::StopReason;
    for (outcome, expected) in [
        (json!({"kind":"finished"}), StopReason::EndTurn),
        (json!({"kind":"cancelled"}), StopReason::Cancelled),
        (
            json!({"kind":"failed","message":"provider failed"}),
            StopReason::Failed {
                message: "provider failed".into(),
                notice: None,
            },
        ),
    ] {
        let mut log = vec![
            request("session/load", json!(1)),
            update("user_message_chunk", "question"),
            update("agent_message_chunk", "answer"),
        ];
        log.push(frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":outcome}}),
        ));
        log.push(result(json!(1)));
        let mut machine = FoldMachineImpl::new();
        let mut visible = Vec::new();
        for (i, entry) in log.iter().enumerate() {
            for event in machine.push(entry.clone()) {
                apply(&mut visible, event.into_owned());
            }
            assert_eq!(visible, fold(log[..=i].iter().cloned()));
        }
        assert_eq!(visible[1].stop, Some(expected));
        // A subsequent ordinary successful empty load still clears history.
        log.extend([request("session/load", json!(2)), result(json!(2))]);
        assert!(fold(log).is_empty());
    }
}

#[test]
fn absent_terminal_fact_retains_partial_tail_for_continuation_and_failed_load_discards_facts() {
    let mut log = vec![
        request("session/load", json!(1)),
        update("user_message_chunk", "question"),
        update("agent_message_chunk", "hel"),
        result(json!(1)),
    ];
    assert_eq!(fold(log.clone())[1].stop, None);
    log.push(update("agent_message_chunk", "lo"));
    let complete = frame(
        "to_server",
        json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
    );
    log.push(complete.clone());
    let finished = fold(log.clone());
    assert_eq!(finished.len(), 2);
    assert_eq!(
        finished[1].parts.first(),
        Some(&MessagePart::Text {
            text: "hello".into()
        })
    );
    assert_eq!(
        finished[1].stop,
        Some(crate::domain::model::StopReason::EndTurn)
    );
    log.extend([
        request("session/load", json!(2)),
        update("user_message_chunk", "wrong"),
        update("agent_message_chunk", "wrong"),
        complete,
        frame(
            "to_server",
            json!({"id":2,"error":{"code":-32603,"message":"failed"}}),
        ),
    ]);
    assert_eq!(fold(log), finished);
}

#[test]
fn recovered_user_boundaries_open_new_turns_and_never_echo_a_correlated_prompt() {
    let mut log = vec![
        request("session/load", json!(1)),
        update("user_message_chunk", "older"),
        update("agent_message_chunk", "answer"),
        result(json!(1)),
        frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
        ),
        update("user_message_chunk", "newer"),
        update("agent_message_chunk", "next answer"),
        frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
        ),
    ];
    let recovered = fold(log.clone());
    assert_eq!(recovered.len(), 4);
    assert_eq!(recovered[0].id, recovered[1].id);
    assert_eq!(recovered[2].id, recovered[3].id);
    assert_ne!(recovered[0].id, recovered[2].id);
    log.push(frame("to_runtime", json!({"id":9,"method":"session/prompt","params":{"sessionId":"s","prompt":[{"type":"text","text":"local"}]}})));
    log.push(update("user_message_chunk", "local"));
    log.push(update("agent_message_chunk", "live answer"));
    log.push(frame("to_server", json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}})));
    let pending = fold(log.clone());
    assert_eq!(pending.len(), 6);
    assert!(
        pending[5].stop.is_none(),
        "a lifecycle fact cannot complete a correlated pending prompt"
    );
    log.push(frame(
        "to_server",
        json!({"id":9,"result":{"stopReason":"end_turn"}}),
    ));
    assert_eq!(
        fold(log)[5].stop,
        Some(crate::domain::model::StopReason::EndTurn)
    );
}

#[test]
fn initialization_during_load_is_staged_until_commit() {
    use crate::domain::model::Harness;

    let mut machine = FoldMachineImpl::new();
    machine.push(request("initialize", json!(0)));
    machine.push(request("session/load", json!(1)));
    assert!(machine.push(frame(
        "to_server",
        json!({"id":0,"result":{"protocolVersion":1,"agentCapabilities":{},"agentInfo":{"name":"cursor","version":"1"}}}),
    )).is_empty());
    assert_eq!(machine.metadata().harness, Harness::Unknown);
    let events = machine.push(result(json!(1)));
    assert!(matches!(&events[0], FoldEvent::MessagesReplaced(_)));
    assert!(
        matches!(&events[1], FoldEvent::MetadataUpdated(metadata) if metadata.harness == Harness::Cursor)
    );
    assert_eq!(machine.metadata().harness, Harness::Cursor);
}

#[test]
fn load_keeps_live_status_and_ready_aborts_replacement() {
    for status in ["custom_status", "acp_ready"] {
        let mut machine = FoldMachineImpl::new();
        for entry in parse_log(TURN) {
            machine.push(entry);
        }
        let old = machine.messages().to_vec();
        machine.push(event("before_load"));
        machine.push(request("session/load", json!(1)));
        machine.push(update("agent_message_chunk", "replacement"));
        assert!(
            matches!(&machine.push(event(status))[0], FoldEvent::MetadataUpdated(metadata) if metadata.status.as_deref() == Some(status))
        );
        assert_eq!(machine.messages(), old);
        let events = machine.push(result(json!(1)));
        if status == "acp_ready" {
            assert!(events.is_empty());
            assert!(
                machine
                    .push(update("agent_message_chunk", "late"))
                    .is_empty()
            );
            assert_eq!(machine.messages(), old);
        } else {
            assert!(matches!(&events[0], FoldEvent::MessagesReplaced(_)));
            assert_ne!(machine.messages(), old);
        }
        assert_eq!(machine.metadata().status.as_deref(), Some(status));
    }
}

#[test]
fn recovered_history_appears_only_through_a_later_standard_load() {
    // A pending prompt's turn stays open while older provider history is
    // recovered out of band; nothing changes until the client loads.
    let mut log = vec![frame(
        "to_runtime",
        json!({"id":31,"method":"session/prompt","params":{"sessionId":"s","prompt":[{"type":"text","text":"new question"}]}}),
    )];
    log.extend([
        update("agent_message_chunk", "new answer"),
        frame(
            "to_server",
            json!({"id":31,"result":{"stopReason":"end_turn"}}),
        ),
    ]);
    let live = fold(log.clone());
    assert_eq!(live.len(), 2);
    log.extend([
        request("session/load", json!(32)),
        update("user_message_chunk", "old question"),
        update("agent_message_chunk", "old answer"),
        frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
        ),
        update("user_message_chunk", "new question"),
        update("agent_message_chunk", "new answer"),
        frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
        ),
    ]);
    assert_eq!(
        fold(log.clone()),
        live,
        "history is hidden until the load succeeds"
    );
    log.push(result(json!(32)));
    let mut machine = FoldMachineImpl::new();
    let mut visible = Vec::new();
    for (i, entry) in log.iter().enumerate() {
        for event in machine.push(entry.clone()) {
            apply(&mut visible, event.into_owned());
        }
        assert_eq!(visible, fold(log[..=i].iter().cloned()));
    }
    assert_eq!(visible.len(), 4);
    assert_eq!(visible[0].id, visible[1].id);
    assert_eq!(visible[2].id, visible[3].id);
    assert_ne!(visible[0].id, visible[2].id);
    assert_eq!(
        visible[0].parts.first(),
        Some(&MessagePart::Text {
            text: "old question".into()
        })
    );
    assert_eq!(
        visible[2].parts.first(),
        Some(&MessagePart::Text {
            text: "new question".into()
        })
    );
    assert_eq!(
        visible[3].stop,
        Some(crate::domain::model::StopReason::EndTurn)
    );
}

#[test]
fn trusted_system_and_quiet_inputs_survive_repeated_chunked_history_replay() {
    use crate::domain::log::Message;
    use agent_client_protocol::schema::v1::{RequestId, SessionId};
    use agent_runtime_protocol::domain::{
        action::AgentAction,
        notification::{Notification, NotificationEvent, NotificationInput, notification_context},
    };
    let event = Notification {
        id: macro_uuid::generate_uuid_v7(),
        created_at: "2026-10-21T00:00:00Z".into(),
        event: NotificationEvent::AppConnected {
            app_slug: "app".into(),
            app: "Calendar".into(),
        },
    };
    for system_turn in [true, false] {
        let mut action = AgentAction::prompt("owner request");
        if let AgentAction::Prompt(prompt) = &mut action {
            prompt.notifications = Some(NotificationInput {
                notifications: vec![event.clone()],
                system_turn,
            });
        }
        let original = AgentSessionLog {
            agent_session_id: super::util::test_session(),
            user_id: None,
            logged_at: None,
            content: Message::Notification(
                action
                    .to_runtime(&SessionId::new("s"), RequestId::Str("event".into()))
                    .unwrap(),
            ),
        };
        let mut frames = vec![
            original,
            update("agent_message_chunk", "<noop/>"),
            frame(
                "to_server",
                json!({"id":"event","result":{"stopReason":"end_turn"}}),
            ),
        ];
        let xml = notification_context(&[event.clone()]).unwrap();
        for epoch in [5, 6] {
            frames.extend([
                request("initialize", json!(0)),
                result(json!(0)),
                request("session/load", json!(epoch)),
                update("user_message_chunk", &xml[..10]),
                update("user_message_chunk", &xml[10..]),
                update("user_message_chunk", "owner request"),
                update("agent_message_chunk", "<noop/>"),
                update("user_message_chunk", "next question"),
                update("agent_message_chunk", "answer"),
                result(json!(epoch)),
            ]);
        }
        let mut machine = FoldMachineImpl::new();
        for entry in frames {
            machine.push(entry);
        }
        assert_eq!(machine.metadata().notifications.len(), 1);
        let text: Vec<_> = machine
            .messages()
            .iter()
            .filter_map(|message| message.last_text())
            .collect();
        if system_turn {
            assert_eq!(text, ["next question", "answer"]);
            assert_eq!(machine.metadata().noop_turn, Some(0));
        } else {
            assert_eq!(
                text,
                ["owner request", "<noop/>", "next question", "answer"]
            );
            assert_eq!(machine.metadata().noop_turn, None);
        }
        for entry in [
            request("initialize", json!(0)),
            result(json!(0)),
            request("session/load", json!(7)),
            update("user_message_chunk", &xml),
            update("user_message_chunk", "owner request"),
            update("agent_message_chunk", "<noop/>"),
            result(json!(7)),
        ] {
            machine.push(entry);
        }
        if system_turn {
            assert!(machine.messages().is_empty());
            assert_eq!(machine.metadata().noop_turn, Some(0));
        }
        for entry in [
            request("initialize", json!(0)),
            result(json!(0)),
            request("session/load", json!(8)),
            update("user_message_chunk", &xml),
            update("user_message_chunk", "different user request"),
            update("agent_message_chunk", "<noop/>"),
            result(json!(8)),
        ] {
            machine.push(entry);
        }
        assert!(machine.messages().iter().any(|message| {
            message
                .last_text()
                .is_some_and(|text| text.contains("different user request"))
        }));
        assert_eq!(
            machine.messages().last().unwrap().last_text().as_deref(),
            Some("<noop/>")
        );
    }
}

#[test]
fn history_replay_drops_a_trailing_noop_after_prose_like_the_live_fold() {
    use crate::domain::log::Message;
    use agent_client_protocol::schema::v1::{RequestId, SessionId};
    use agent_runtime_protocol::domain::{
        action::AgentAction,
        notification::{Notification, NotificationEvent, notification_context},
    };
    let event = Notification {
        id: macro_uuid::generate_uuid_v7(),
        created_at: "2026-10-21T00:00:00Z".into(),
        event: NotificationEvent::AppConnected {
            app_slug: "app".into(),
            app: "Calendar".into(),
        },
    };
    let original = AgentSessionLog {
        agent_session_id: super::util::test_session(),
        user_id: None,
        logged_at: None,
        content: Message::Notification(
            AgentAction::notification(vec![event.clone()])
                .to_runtime(&SessionId::new("s"), RequestId::Str("event".into()))
                .unwrap(),
        ),
    };
    let xml = notification_context(&[event]).unwrap();
    let frames = vec![
        original,
        update("agent_message_chunk", "Calendar is connected."),
        update("agent_message_chunk", "\n\n<no"),
        update("agent_message_chunk", "op/>"),
        frame(
            "to_server",
            json!({"id":"event","result":{"stopReason":"end_turn"}}),
        ),
        request("initialize", json!(0)),
        result(json!(0)),
        request("session/load", json!(5)),
        update("user_message_chunk", &xml),
        update("agent_message_chunk", "Calendar is connected."),
        update("agent_message_chunk", "\n\n<noop/>"),
        update("user_message_chunk", "next question"),
        update("agent_message_chunk", "answer"),
        result(json!(5)),
    ];
    let mut machine = FoldMachineImpl::new();
    for entry in frames {
        machine.push(entry);
    }
    let text: Vec<_> = machine
        .messages()
        .iter()
        .map(|message| message.readable_text())
        .collect();
    assert_eq!(text, ["Calendar is connected.", "next question", "answer"]);
    assert_eq!(machine.metadata().noop_turn, None);
}

#[test]
fn an_untrusted_xml_prefix_is_still_user_text() {
    let mut frames = replay(json!(8));
    frames.insert(
        3,
        update(
            "user_message_chunk",
            "<m-notifications>untrusted</m-notifications>",
        ),
    );
    assert!(fold(frames).iter().any(|message| {
        message
            .last_text()
            .is_some_and(|text| text.contains("untrusted"))
    }));
}

/// A runtime replays history on load, so every replayed frame is stored at
/// the load: a replayed reply's end says nothing about when it was sent.
#[test]
fn a_replayed_reply_has_no_time() {
    let loaded_at = "2026-10-15T14:02:00Z".parse().unwrap();
    let log = [
        request("session/load", json!(1)),
        update("user_message_chunk", "question"),
        update("agent_message_chunk", "answer"),
        frame(
            "to_server",
            json!({"method":"_session/turn_complete","params":{"sessionId":"s","outcome":{"kind":"finished"}}}),
        ),
        result(json!(1)),
    ]
    .map(|entry| AgentSessionLog {
        logged_at: Some(loaded_at),
        ..entry
    });

    let folded = fold(log);

    assert!(folded[1].stop.is_some());
    assert_eq!(folded[1].posted_at, None);
}
