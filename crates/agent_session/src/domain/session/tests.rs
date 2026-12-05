//! Machine behavior and the actor's log boundary.

use agent_client_protocol::schema::v1::{
    AgentCapabilities, HttpHeader, InitializeResponse, McpCapabilities, McpServer, McpServerHttp,
    NewSessionResponse, PermissionOption, PermissionOptionKind, RequestId,
    RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse, Response,
    ResumeSessionResponse, SelectedPermissionOutcome, SessionCapabilities,
    SessionResumeCapabilities, ToolCallUpdate, ToolCallUpdateFields,
};
use agent_client_protocol::{JsonRpcMessage, RawJsonRpcMessage};
use agent_runtime_protocol::domain::action::{
    AgentAction, AgentActionId, AgentPermissionAction, PermissionAnswer,
};
use agent_runtime_protocol::domain::schema::v0::{
    AcpMessage, SystemEvent, ToRuntimeMessage, ToServerMessage,
};
use macro_user_id::user_id::MacroUserIdStr;

use crate::PROTOCOL_VERSION;
use crate::domain::error::AgentSessionError;
use crate::domain::model::AgentSessionId;

use super::{
    CloseReason, Effect, Input, PermissionPolicy, RuntimeStatus, SessionMachine,
    SessionRestoreSupport, StopReason,
};

const CREDENTIAL: &str = "Bearer placeholder-session-credential";

fn machine() -> SessionMachine<u32> {
    machine_under(PermissionPolicy::AutoAccept)
}

fn machine_under(policy: PermissionPolicy) -> SessionMachine<u32> {
    SessionMachine::new(
        AgentSessionId::TEST_A,
        "/workspace".to_owned(),
        Vec::new(),
        policy,
    )
}

/// A live machine under `policy`, past the whole handshake.
fn live_machine_under(policy: PermissionPolicy) -> SessionMachine<u32> {
    let mut machine = machine_under(policy);
    begin_opening(&mut machine);
    machine.handle(session_opened("acp-42"));
    machine
}

fn command(text: &str, token: u32) -> Input<u32> {
    command_with_id(text, AgentActionId::mint(), token)
}

fn command_with_id(text: &str, action_id: AgentActionId, token: u32) -> Input<u32> {
    Input::Command {
        from: Some(MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")),
        action: AgentAction::prompt(text),
        action_id,
        token,
    }
}

fn set_model_with_id(model: &str, action_id: AgentActionId, token: u32) -> Input<u32> {
    Input::Command {
        from: None,
        action: AgentAction::set_model(model),
        action_id,
        token,
    }
}

fn acp_ready() -> Input<u32> {
    Input::Inbound(ToServerMessage::Event {
        event: SystemEvent::AcpReady,
    })
}

fn frame(frame: RawJsonRpcMessage) -> Input<u32> {
    Input::Inbound(ToServerMessage::Acp(AcpMessage(frame)))
}

fn initialized() -> Input<u32> {
    initialized_with(InitializeResponse::new(PROTOCOL_VERSION))
}

fn initialized_with(response: InitializeResponse) -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id(0),
        Ok(serde_json::to_value(response).expect("a serializable response")),
    ))
}

fn initialization_refused() -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id(0),
        Err(agent_client_protocol::Error::internal_error()),
    ))
}

fn begin_opening(machine: &mut SessionMachine<u32>) {
    machine.handle(acp_ready());
    machine.handle(initialized());
}

/// The answer to `session/new`, sent after initialization completes.
fn session_opened(session_id: &'static str) -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id(1),
        Ok(serde_json::to_value(NewSessionResponse::new(session_id))
            .expect("a serializable response")),
    ))
}

fn session_refused() -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id(1),
        Err(agent_client_protocol::Error::internal_error()),
    ))
}

/// The request ids of every `Send` effect, in order.
fn sent_request_ids(effects: &[Effect<u32>]) -> Vec<RequestId> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send {
                message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
                ..
            } => Some(request.id.clone()),
            _ => None,
        })
        .collect()
}

fn sent_methods(effects: &[Effect<u32>]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send {
                message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
                ..
            } => Some(request.method.to_string()),
            Effect::Send {
                message:
                    ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Notification(
                        notification,
                    ))),
                ..
            } => Some(notification.method.to_string()),
            _ => None,
        })
        .collect()
}

/// The machine's own request ids carry the session, so sessions sharing one
/// connection cannot collide.
fn request_id(n: u64) -> RequestId {
    RequestId::Str(format!("agent_session:{}:{n}", AgentSessionId::TEST_A))
}

#[test]
fn a_command_while_booting_queues_silently() {
    let mut machine = machine();

    let effects = machine.handle(command("fix the test", 1));

    assert!(effects.is_empty());
    assert_eq!(machine.pending_count(), 1);
    assert_eq!(machine.status(), RuntimeStatus::Booting);
}

#[test]
fn recovery_waits_for_prompt_then_loads_with_a_new_durable_boundary() {
    for active in [false, true] {
        let mut machine = machine();
        begin_opening(&mut machine);
        machine.handle(session_opened("cursor-session"));
        machine.initialization_persisted(macro_uuid::generate_uuid_v7());
        let prompt = if active {
            Some(sent_request_ids(&machine.handle(command("current", 1)))[0].clone())
        } else {
            None
        };
        let mut effects = machine.handle(Input::Inbound(ToServerMessage::Event {
            event: SystemEvent::ReloadRequired,
        }));
        if let Some(prompt) = prompt {
            assert!(sent_methods(&effects).is_empty());
            assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
            effects = machine.handle(frame(RawJsonRpcMessage::response(
                prompt,
                Ok(serde_json::json!({"stopReason":"end_turn"})),
            )));
            assert!(
                effects
                    .iter()
                    .any(|effect| matches!(effect, Effect::Log { .. })),
                "the answer is logged; the fold reads the turn's end from there"
            );
        }
        assert_eq!(sent_methods(&effects), ["initialize"]);
        let initialize = sent_request_ids(&effects)[0].clone();
        assert!(machine.handle(command("queued", 2)).is_empty());
        let boundary = macro_uuid::generate_uuid_v7();
        machine.initialization_persisted(boundary);
        let response = InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new()
                .load_session(true)
                .session_capabilities(
                    SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
                ),
        );
        let opening = machine.handle(frame(RawJsonRpcMessage::response(
            initialize,
            Ok(serde_json::to_value(response).unwrap()),
        )));
        assert_eq!(
            sent_methods(&opening),
            ["session/load"],
            "recovery must not prefer generic resume"
        );
        let load = sent_request_ids(&opening)[0].clone();
        let committed = machine.handle(frame(RawJsonRpcMessage::response(
            load,
            Ok(serde_json::json!({})),
        )));
        assert!(
            matches!(&committed[0], Effect::Log { boundary: Some(selected), .. } if selected.initialization_log_id == boundary)
        );
        assert_eq!(sent_methods(&committed), ["session/prompt"]);
    }
}

#[test]
fn acp_ready_logs_then_sends_initialize() {
    let mut machine = machine();

    let effects = machine.handle(acp_ready());

    assert!(matches!(effects[0], Effect::Log { .. }));
    assert_eq!(sent_request_ids(&effects), [request_id(0)]);
    assert_eq!(effects.len(), 2);
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);
}

#[test]
fn recovery_while_a_load_reply_is_queued_loads_again_before_dispatch() {
    let mut machine = machine();
    begin_opening(&mut machine);
    machine.handle(session_opened("cursor-session"));
    let requirement = || {
        Input::Inbound(ToServerMessage::Event {
            event: SystemEvent::ReloadRequired,
        })
    };
    let initialize = sent_request_ids(&machine.handle(requirement()))[0].clone();
    machine.initialization_persisted(macro_uuid::generate_uuid_v7());
    let opening = machine.handle(frame(RawJsonRpcMessage::response(
        initialize,
        Ok(serde_json::to_value(
            InitializeResponse::new(PROTOCOL_VERSION)
                .agent_capabilities(AgentCapabilities::new().load_session(true)),
        )
        .unwrap()),
    )));
    assert!(machine.handle(requirement()).is_empty());
    assert!(machine.handle(command("queued", 1)).is_empty());
    let again = machine.handle(frame(RawJsonRpcMessage::response(
        sent_request_ids(&opening)[0].clone(),
        Ok(serde_json::json!({})),
    )));
    assert_eq!(sent_methods(&again), ["initialize"]);
    assert_eq!(machine.pending_count(), 1);
}

#[test]
fn initialize_success_sends_session_new() {
    let mut machine = machine();
    machine.handle(acp_ready());

    let effects = machine.handle(initialized());

    assert!(matches!(effects[0], Effect::Log { .. }));
    assert_eq!(sent_request_ids(&effects), [request_id(1)]);
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);
}

#[test]
fn session_opening_sends_servers_while_its_log_shape_removes_credentials() {
    use crate::domain::model::Message;
    use agent_client_protocol::schema::v1::HttpHeader;

    let server = McpServer::Http(
        McpServerHttp::new("macro", "https://egress.example.test/mcp-macro")
            .headers(vec![HttpHeader::new("Authorization", CREDENTIAL)]),
    );
    let mut machine = SessionMachine::new(
        AgentSessionId::TEST_A,
        "/workspace".to_owned(),
        vec![server],
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    let effects = machine.handle(initialized());
    let opening = effects
        .iter()
        .find_map(|effect| match effect {
            Effect::Send { message, .. } => match message {
                ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request)))
                    if request.method.as_ref() == "session/new" =>
                {
                    Some(message)
                }
                _ => None,
            },
            _ => None,
        })
        .expect("session/new sent");

    let wire = serde_json::to_string(opening).unwrap();
    assert!(wire.contains(CREDENTIAL));
    let logged = serde_json::to_value(Message::ToRuntime(opening.clone())).unwrap();
    assert!(!logged.to_string().contains(CREDENTIAL));
    assert_eq!(
        logged["content"]["params"]["mcpServers"],
        serde_json::json!([])
    );
}

#[test]
fn refused_initialize_fails_the_queue_and_stops() {
    let mut machine = machine();
    machine.handle(command("doomed", 1));
    machine.handle(acp_ready());

    let effects = machine.handle(initialization_refused());

    assert!(matches!(
        effects[..],
        [
            Effect::Log { .. },
            Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::Disconnected(_))
            },
            Effect::Stop {
                reason: StopReason::InitializationRefused
            },
        ]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn a_second_acp_ready_only_logs() {
    let mut machine = machine();
    machine.handle(acp_ready());

    let effects = machine.handle(acp_ready());

    assert!(matches!(effects[..], [Effect::Log { .. }]));
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);
}

#[test]
fn session_new_success_flushes_the_queue() {
    let mut machine = machine();
    // One prompt and one model change: at most one turn-occupying action is
    // ever pending, because the harness dispatches its queue one turn at a
    // time - the machine asserts that contract rather than managing it.
    machine.handle(command("first", 1));
    machine.handle(set_model_with_id("opus", AgentActionId::mint(), 2));
    begin_opening(&mut machine);

    let effects = machine.handle(session_opened("acp-42"));

    assert!(matches!(
        effects[..],
        [
            Effect::Log { .. },
            Effect::PersistAcpSession { .. },
            Effect::Send { .. },
            Effect::Complete {
                token: 1,
                result: Ok(())
            },
            Effect::Send { .. },
            Effect::Complete {
                token: 2,
                result: Ok(())
            },
        ]
    ));
    assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
    assert_eq!(machine.pending_count(), 0);
    assert_eq!(
        machine.status().session_id().map(ToString::to_string),
        Some("acp-42".to_owned())
    );
}

#[test]
fn initial_model_selection_holds_prompts_until_the_runtime_confirms_it() {
    let mut machine = machine().with_initial_model(Some("gpt-5.6-luna".into()));
    machine.handle(command("hello", 1));
    begin_opening(&mut machine);
    let effects = machine.handle(session_opened("acp-42"));
    assert_eq!(sent_methods(&effects), ["session/set_config_option"]);
    let Effect::Send { message, .. } = &effects[1] else {
        panic!("expected the initial model change");
    };
    let request = serde_json::to_value(message).unwrap();
    assert_eq!(request["params"]["configId"], "model");
    assert_eq!(request["params"]["value"], "gpt-5.6-luna");
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);
    assert_eq!(machine.pending_count(), 1);

    // An unrelated reply cannot release the prompt.
    let response = serde_json::json!({"configOptions": [{
        "id": "model", "name": "Model", "type": "select",
        "currentValue": "gpt-5.6-luna", "options": []
    }]});
    assert!(
        sent_methods(&machine.handle(frame(RawJsonRpcMessage::response(
            request_id(99),
            Ok(response.clone()),
        ))))
        .is_empty()
    );
    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(response),
    )));
    assert_eq!(sent_methods(&effects), ["session/prompt"]);
    assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, Effect::PersistAcpSession { .. }))
    );
}

#[test]
fn an_unconfirmed_initial_model_never_prompts_the_runtime_default() {
    for response in [
        Err(agent_client_protocol::Error::invalid_params()),
        Ok(serde_json::json!({})),
        Ok(serde_json::json!({"configOptions": [{
            "id": "model", "name": "Model", "type": "select",
            "currentValue": "gpt-6-astra", "options": []
        }]})),
    ] {
        let mut machine = machine().with_initial_model(Some("gpt-5.6-luna".into()));
        machine.handle(command("hello", 1));
        begin_opening(&mut machine);
        machine.handle(session_opened("acp-42"));
        let effects = machine.handle(frame(RawJsonRpcMessage::response(request_id(2), response)));
        assert_eq!(machine.status(), RuntimeStatus::Dead);
        assert!(sent_methods(&effects).is_empty());
        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, Effect::PersistAcpSession { .. }))
        );
        assert!(effects.iter().any(|effect| matches!(
            effect,
            Effect::Complete {
                token: 1,
                result: Err(_)
            }
        )));
    }
}

#[test]
fn reconnect_uses_session_resume_when_the_agent_supports_it() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    )
    .with_initial_model(Some("a-different-default".into()));
    machine.handle(command("continue", 1));
    machine.handle(acp_ready());
    let initialized = InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
        AgentCapabilities::new().session_capabilities(
            SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
        ),
    );

    let opening = machine.handle(initialized_with(initialized));

    assert_eq!(sent_methods(&opening), ["session/resume"]);
    let resumed = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(1),
        Ok(serde_json::to_value(ResumeSessionResponse::new()).unwrap()),
    )));
    assert!(matches!(
        resumed[..],
        [
            Effect::Log { .. },
            Effect::Send { .. },
            Effect::Complete {
                token: 1,
                result: Ok(())
            }
        ]
    ));
    assert_eq!(machine.status().session_id().unwrap().to_string(), "acp-42");
}

#[test]
fn reconnect_falls_back_to_session_load() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    let initialized = InitializeResponse::new(PROTOCOL_VERSION)
        .agent_capabilities(AgentCapabilities::new().load_session(true));

    let opening = machine.handle(initialized_with(initialized));

    assert_eq!(sent_methods(&opening), ["session/load"]);
}

#[test]
fn reconnect_stops_when_the_agent_cannot_restore_sessions() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );
    machine.handle(command("cannot continue", 1));
    machine.handle(acp_ready());

    let effects = machine.handle(initialized());

    // The handshake itself succeeded, so its result is still announced: this
    // session cannot restore itself, but the connection is initialized and a
    // new session on it would not have to handshake again.
    assert!(matches!(
        effects[..],
        [
            Effect::Log { .. },
            Effect::Initialized { .. },
            Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::ResumeUnsupported(_))
            },
            Effect::Stop {
                reason: StopReason::ResumeUnsupported
            }
        ]
    ));
}

#[test]
fn a_live_command_sends_then_completes() {
    let mut machine = machine();
    begin_opening(&mut machine);
    machine.handle(session_opened("acp-42"));

    let effects = machine.handle(command("now", 7));

    assert!(matches!(
        effects[..],
        [
            Effect::Send { .. },
            Effect::Complete {
                token: 7,
                result: Ok(())
            }
        ]
    ));
}

#[test]
fn queued_actions_carry_their_sender_onto_the_wire() {
    let mut machine = machine();
    machine.handle(command("first", 1));
    begin_opening(&mut machine);

    let effects = machine.handle(session_opened("acp-42"));

    let senders: Vec<_> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send { from, .. } => from.clone(),
            _ => None,
        })
        .collect();
    assert_eq!(senders.len(), 1);
    assert_eq!(senders[0].to_string(), "macro|owner@example.com");
}

#[test]
fn a_refused_session_new_fails_the_queue_and_stops() {
    let mut machine = machine();
    machine.handle(command("doomed", 1));
    begin_opening(&mut machine);

    let effects = machine.handle(session_refused());

    assert!(matches!(
        effects[..],
        [
            Effect::Log { .. },
            Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::Disconnected(_))
            },
            Effect::Stop {
                reason: StopReason::SessionRefused
            },
        ]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn an_unintelligible_session_new_answer_stops() {
    let mut machine = machine();
    begin_opening(&mut machine);

    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(1),
        Ok(serde_json::json!({ "not": "a session" })),
    )));

    assert!(matches!(
        effects[..],
        [Effect::Log { .. }, Effect::Stop { .. }]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn a_foreign_frame_while_handshaking_only_logs() {
    let mut machine = machine();
    machine.handle(acp_ready());

    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        RequestId::Str("someone-else:9".to_owned()),
        Ok(serde_json::json!({})),
    )));

    assert!(matches!(effects[..], [Effect::Log { .. }]));
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);
}

#[test]
fn a_live_frame_only_logs() {
    let mut machine = machine();
    begin_opening(&mut machine);
    machine.handle(session_opened("acp-42"));

    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::json!({})),
    )));

    assert!(matches!(effects[..], [Effect::Log { .. }]));
    assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
}

#[test]
fn auto_accept_prefers_allow_always_so_the_agent_does_not_block() {
    let mut machine = live_machine_under(PermissionPolicy::AutoAccept);
    let effects = machine.handle(permission_request(
        permission_id(0),
        vec![
            PermissionOption::new("once", "Allow once", PermissionOptionKind::AllowOnce),
            PermissionOption::new("always", "Always allow", PermissionOptionKind::AllowAlways),
            PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
        ],
    ));

    assert!(matches!(effects.first(), Some(Effect::Log { .. })));
    assert_eq!(
        permission_outcome(&effects[1], &permission_id(0)),
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("always"))
    );
}

#[test]
fn auto_accept_falls_back_to_allow_once() {
    let mut machine = live_machine_under(PermissionPolicy::AutoAccept);
    let effects = machine.handle(permission_request(
        permission_id(0),
        vec![
            PermissionOption::new("once", "Allow once", PermissionOptionKind::AllowOnce),
            PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
        ],
    ));

    assert_eq!(
        permission_outcome(&effects[1], &permission_id(0)),
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("once"))
    );
}

#[test]
fn auto_accept_cancels_a_request_without_an_allow_option() {
    let mut machine = live_machine_under(PermissionPolicy::AutoAccept);
    let effects = machine.handle(permission_request(permission_id(0), Vec::new()));

    assert_eq!(
        permission_outcome(&effects[1], &permission_id(0)),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn a_withdrawn_bypass_holds_the_next_request_open() {
    let mut machine = live_machine_under(PermissionPolicy::AutoAccept);

    assert!(
        machine
            .handle(Input::SetPermissionPolicy(PermissionPolicy::Prompt))
            .is_empty()
    );
    let effects = machine.handle(permission_request(permission_id(0), allow_or_reject()));

    assert!(matches!(effects[..], [Effect::Log { .. }]));
}

#[test]
fn a_granted_bypass_answers_the_next_request() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);

    machine.handle(Input::SetPermissionPolicy(PermissionPolicy::AutoAccept));
    let effects = machine.handle(permission_request(permission_id(0), allow_or_reject()));

    assert!(matches!(
        permission_outcome(&effects[1], &permission_id(0)),
        RequestPermissionOutcome::Selected(_)
    ));
}

#[test]
fn prompting_holds_the_request_open_and_only_logs_it() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    let effects = machine.handle(permission_request(permission_id(0), allow_or_reject()));

    assert!(matches!(effects[..], [Effect::Log { .. }]));
}

#[test]
fn a_users_answer_is_sent_as_the_agents_response_and_attributed_to_them() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(permission_answer(permission_id(0), "allow", 7));

    let [
        Effect::Send { from, .. },
        Effect::Complete {
            token: 7,
            result: Ok(()),
        },
    ] = &effects[..]
    else {
        panic!("expected the response then the caller's completion, got {effects:?}");
    };
    assert_eq!(
        from.as_ref().map(ToString::to_string).as_deref(),
        Some("macro|owner@example.com")
    );
    assert_eq!(
        permission_outcome(&effects[0], &permission_id(0)),
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("allow"))
    );
    // Answered: a second answer has nothing to resolve.
    let effects = machine.handle(permission_answer(permission_id(0), "allow", 8));
    assert!(matches!(
        effects[..],
        [Effect::Complete {
            token: 8,
            result: Err(AgentSessionError::PermissionRequestNotFound(_))
        }]
    ));
}

#[test]
fn numeric_request_ids_are_answered_by_the_same_number() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(RequestId::Number(7), allow_or_reject()));

    let effects = machine.handle(permission_answer(RequestId::Number(7), "reject", 1));

    assert_eq!(
        permission_outcome(&effects[0], &RequestId::Number(7)),
        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("reject"))
    );
}

#[test]
fn an_answer_naming_an_unoffered_option_is_refused_and_the_request_stays_open() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(permission_answer(permission_id(0), "sudo", 1));
    assert!(matches!(
        effects[..],
        [Effect::Complete {
            token: 1,
            result: Err(AgentSessionError::PermissionOptionUnknown(_))
        }]
    ));

    let effects = machine.handle(permission_answer(permission_id(0), "allow", 2));
    assert!(matches!(
        effects[..],
        [
            Effect::Send { .. },
            Effect::Complete {
                token: 2,
                result: Ok(())
            }
        ]
    ));
}

#[test]
fn a_cancelled_answer_needs_no_option() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(Input::Command {
        from: None,
        action: AgentAction::RespondToPermission(AgentPermissionAction {
            request_id: permission_id(0),
            answer: PermissionAnswer::Cancelled,
        }),
        action_id: AgentActionId::mint(),
        token: 1,
    });

    assert_eq!(
        permission_outcome(&effects[0], &permission_id(0)),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn an_answer_before_the_session_is_live_is_never_queued() {
    let mut machine = machine_under(PermissionPolicy::Prompt);

    let effects = machine.handle(permission_answer(permission_id(0), "allow", 1));

    assert!(matches!(
        effects[..],
        [Effect::Complete {
            token: 1,
            result: Err(AgentSessionError::PermissionRequestNotFound(_))
        }]
    ));
    assert_eq!(machine.pending_count(), 0);
}

#[test]
fn an_answer_to_a_dead_session_is_a_disconnect() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));
    machine.handle(Input::Closed(CloseReason::TransportClosed));

    let effects = machine.handle(permission_answer(permission_id(0), "allow", 1));

    assert!(matches!(
        effects[..],
        [Effect::Complete {
            token: 1,
            result: Err(AgentSessionError::Disconnected(_))
        }]
    ));
}

#[test]
fn stop_cancels_open_permission_requests_after_the_cancel_notification() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(Input::Command {
        from: None,
        action: AgentAction::Stop,
        action_id: AgentActionId::mint(),
        token: 1,
    });

    assert_eq!(sent_methods(&effects), vec!["session/cancel"]);
    let [
        Effect::Send { .. },
        cancelled @ Effect::Send { .. },
        Effect::Complete { token: 1, .. },
    ] = &effects[..]
    else {
        panic!("expected cancel, then the cancelled response, then completion; got {effects:?}");
    };
    assert_eq!(
        permission_outcome(cancelled, &permission_id(0)),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn a_turn_ending_cancels_whatever_the_agent_left_open() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    let action_id = AgentActionId::mint();
    machine.handle(command_with_id("run it", action_id, 1));
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        action_id.to_request_id(),
        Ok(serde_json::json!({ "stopReason": "end_turn" })),
    )));

    let [Effect::Log { .. }, cancelled @ Effect::Send { .. }] = &effects[..] else {
        panic!("expected log and cancelled response; got {effects:?}");
    };
    assert_eq!(
        permission_outcome(cancelled, &permission_id(0)),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn an_abandoned_session_cancels_open_requests_before_stopping() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(Input::Closed(CloseReason::Abandoned));

    let [cancelled @ Effect::Send { .. }, Effect::Stop { .. }] = &effects[..] else {
        panic!("expected the cancelled response then stop; got {effects:?}");
    };
    assert_eq!(
        permission_outcome(cancelled, &permission_id(0)),
        RequestPermissionOutcome::Cancelled
    );
}

#[test]
fn a_dead_transport_gets_no_cancellations_it_cannot_carry() {
    let mut machine = live_machine_under(PermissionPolicy::Prompt);
    machine.handle(permission_request(permission_id(0), allow_or_reject()));

    let effects = machine.handle(Input::Closed(CloseReason::TransportClosed));

    assert!(matches!(effects[..], [Effect::Stop { .. }]));
}

fn allow_or_reject() -> Vec<PermissionOption> {
    vec![
        PermissionOption::new("allow", "Allow once", PermissionOptionKind::AllowOnce),
        PermissionOption::new("reject", "Reject", PermissionOptionKind::RejectOnce),
    ]
}

fn permission_id(n: u64) -> RequestId {
    RequestId::Str(format!("agent:permission:{n}"))
}

fn permission_request(id: RequestId, options: Vec<PermissionOption>) -> Input<u32> {
    let (method, params) = RequestPermissionRequest::new(
        "acp-42",
        ToolCallUpdate::new("call-1", ToolCallUpdateFields::new()),
        options,
    )
    .to_untyped_message()
    .unwrap()
    .into_parts();
    frame(RawJsonRpcMessage::request(method, params, id).unwrap())
}

fn permission_answer(request_id: RequestId, option_id: &str, token: u32) -> Input<u32> {
    Input::Command {
        from: Some(MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")),
        action: AgentAction::RespondToPermission(AgentPermissionAction {
            request_id,
            answer: PermissionAnswer::Selected {
                option_id: option_id.to_owned(),
            },
        }),
        action_id: AgentActionId::mint(),
        token,
    }
}

/// The outcome carried by a sent permission response to `expected_id`.
fn permission_outcome(effect: &Effect<u32>, expected_id: &RequestId) -> RequestPermissionOutcome {
    let Effect::Send {
        message:
            ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Response(Response::Result {
                id,
                result,
            }))),
        ..
    } = effect
    else {
        panic!("expected a successful ACP permission response, got {effect:?}");
    };
    assert_eq!(id, expected_id);
    serde_json::from_value::<RequestPermissionResponse>(result.clone())
        .unwrap()
        .outcome
}

#[test]
fn closing_fails_the_queue_and_stops() {
    let mut machine = machine();
    machine.handle(command("stranded", 1));
    machine.handle(command("also stranded", 2));

    let effects = machine.handle(Input::Closed(CloseReason::TransportClosed));

    assert!(matches!(
        effects[..],
        [
            Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::Disconnected(_))
            },
            Effect::Complete {
                token: 2,
                result: Err(AgentSessionError::Disconnected(_))
            },
            Effect::Stop {
                reason: StopReason::Closed(CloseReason::TransportClosed)
            },
        ]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn closing_twice_is_idempotent() {
    let mut machine = machine();
    machine.handle(Input::Closed(CloseReason::TransportClosed));

    assert!(
        machine
            .handle(Input::Closed(CloseReason::Abandoned))
            .is_empty()
    );
}

#[test]
fn a_command_after_death_completes_disconnected() {
    let mut machine = machine();
    machine.handle(Input::Closed(CloseReason::TransportClosed));

    let effects = machine.handle(command("too late", 1));

    assert!(matches!(
        effects[..],
        [Effect::Complete {
            token: 1,
            result: Err(AgentSessionError::Disconnected(_))
        }]
    ));
}

#[test]
fn every_inbound_is_logged_first() {
    let mut machine = machine();

    for input in [
        acp_ready(),
        initialized(),
        session_opened("acp-42"),
        frame(RawJsonRpcMessage::response(
            RequestId::Str("unrelated:0".to_owned()),
            Ok(serde_json::json!({})),
        )),
    ] {
        let effects = machine.handle(input);
        assert!(
            matches!(effects.first(), Some(Effect::Log { .. })),
            "an inbound message must be logged before anything reacts to it"
        );
    }
}

#[test]
fn actions_go_out_under_the_ids_they_were_accepted_with() {
    let queued_id = AgentActionId::mint();
    let live_id = AgentActionId::mint();

    let mut machine = machine();
    machine.handle(command_with_id("queued", queued_id, 1));
    let initialize = machine.handle(acp_ready());
    let open = machine.handle(initialized());
    let flushed = machine.handle(session_opened("acp-42"));
    // A model change, because the queued prompt's turn is still in flight and
    // only non-turn actions may go out beside it.
    let live = machine.handle(set_model_with_id("opus", live_id, 2));

    let mut ids = Vec::new();
    for effects in [&initialize, &open, &flushed, &live] {
        ids.extend(sent_request_ids(effects));
    }

    // Handshake requests keep the machine's own counter; each action carries
    // the id it was accepted with, even one that waited in the queue.
    assert_eq!(
        ids,
        [
            request_id(0),
            request_id(1),
            queued_id.to_request_id(),
            live_id.to_request_id()
        ]
    );
}

fn stop(token: u32) -> Input<u32> {
    Input::Command {
        from: Some(MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id")),
        action: AgentAction::Stop,
        action_id: AgentActionId::mint(),
        token,
    }
}

#[test]
fn a_stop_while_booting_leaves_the_queued_prompt_to_run() {
    let mut machine = machine();

    // Queued, because nothing can be sent before the handshake finishes.
    assert!(machine.handle(command("start the work", 1)).is_empty());
    assert_eq!(machine.pending_count(), 1);

    // A stop cancels only the turn that is running - here, none. The queued
    // prompt stays: it will open the next turn, which its caller can stop in
    // turn if they meant that too.
    let effects = machine.handle(stop(2));
    assert!(effects.is_empty(), "nothing completes early: {effects:?}");
    assert_eq!(machine.pending_count(), 2);

    begin_opening(&mut machine);
    let effects = machine.handle(session_opened("acp-1"));

    assert_eq!(
        sent_methods(&effects),
        ["session/prompt", "session/cancel"],
        "the prompt still runs, in the order the actions were accepted"
    );
}

/// The response answering the in-flight prompt's request id, however the
/// turn ended.
fn turn_answered(request_id: RequestId) -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id,
        Ok(serde_json::json!({ "stopReason": "end_turn" })),
    ))
}

/// A live machine with `action_id`'s prompt in flight.
fn machine_with_turn_in_flight(action_id: AgentActionId) -> SessionMachine<u32> {
    let mut machine = machine();
    machine.handle(command_with_id("work", action_id, 1));
    begin_opening(&mut machine);
    machine.handle(session_opened("acp-42"));
    machine
}

/// The machine lets go of the turn on the prompt's answer, whatever shape
/// the answer takes. What the turn *meant* - its stop reason, its last words
/// - is the fold's to say, from the same logged frame.
#[test]
fn the_prompts_response_releases_the_turn() {
    for answer in [
        RawJsonRpcMessage::response(
            AgentActionId::mint().to_request_id(),
            Ok(serde_json::json!({"stopReason":"end_turn"})),
        ),
        RawJsonRpcMessage::response(
            AgentActionId::mint().to_request_id(),
            Err(agent_client_protocol::Error::internal_error()),
        ),
        RawJsonRpcMessage::response(
            AgentActionId::mint().to_request_id(),
            Ok(serde_json::json!({})),
        ),
    ] {
        let action_id =
            AgentActionId::from_request_id(answer.response_id().expect("a response has an id"))
                .expect("the test minted a uuid id");
        let mut machine = machine_with_turn_in_flight(action_id);

        let effects = machine.handle(frame(answer));

        assert!(
            matches!(effects[..], [Effect::Log { .. }]),
            "the answer is logged and nothing else happens here: {effects:?}"
        );
        // Released: the next prompt goes straight out rather than queueing
        // behind a turn the machine still thinks is running.
        let effects = machine.handle(command("next", 9));
        assert_eq!(sent_methods(&effects), ["session/prompt"]);
    }
}

#[test]
fn another_requests_response_does_not_end_the_turn() {
    let action_id = AgentActionId::mint();
    let mut machine = machine_with_turn_in_flight(action_id);

    // A model change answered while the prompt's turn is still running.
    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        AgentActionId::mint().to_request_id(),
        Ok(serde_json::json!({})),
    )));
    assert!(
        matches!(effects[..], [Effect::Log { .. }]),
        "only logged: {effects:?}"
    );

    // The turn is still in flight: its own answer still releases it.
    let effects = machine.handle(turn_answered(action_id.to_request_id()));
    assert!(matches!(effects[..], [Effect::Log { .. }]));
    let effects = machine.handle(command("next", 9));
    assert_eq!(sent_methods(&effects), ["session/prompt"]);
}

#[test]
fn a_death_mid_turn_is_not_a_turn_end() {
    let action_id = AgentActionId::mint();
    let mut machine = machine_with_turn_in_flight(action_id);

    let effects = machine.handle(Input::Closed(CloseReason::TransportClosed));

    assert!(
        matches!(effects[..], [Effect::Stop { .. }]),
        "the session stopped; nothing else was answered: {effects:?}"
    );
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn a_model_change_does_not_disturb_the_queue() {
    let mut machine = machine();

    assert!(machine.handle(command("start the work", 1)).is_empty());
    let effects = machine.handle(Input::Command {
        from: None,
        action: AgentAction::set_model("opus"),
        action_id: AgentActionId::mint(),
        token: 2,
    });

    assert!(
        effects.is_empty(),
        "nothing completes early, got {effects:?}"
    );
    assert_eq!(
        machine.pending_count(),
        2,
        "both are still queued, in order"
    );
}

/// The `cwd` of every sent request with the given method.
fn sent_cwds(effects: &[Effect<u32>], method: &str) -> Vec<String> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send {
                message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
                ..
            } if request.method.as_ref() == method => {
                let params = request
                    .params
                    .clone()
                    .expect("the request has params")
                    .into_value();
                Some(params["cwd"].as_str().expect("cwd is a string").to_owned())
            }
            _ => None,
        })
        .collect()
}

#[test]
fn session_new_carries_the_sessions_workspace() {
    let mut machine = SessionMachine::new(
        AgentSessionId::TEST_A,
        "/home/operator/code".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    let effects = machine.handle(initialized());

    // The session/new request works in the row's directory, not a constant.
    assert_eq!(sent_cwds(&effects, "session/new"), ["/home/operator/code"]);
}

#[test]
fn session_new_names_the_macro_session_and_permission_policy_in_meta() {
    let mut machine = SessionMachine::new(
        AgentSessionId::TEST_A,
        "/home/operator/code".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    let effects = machine.handle(initialized());

    let named: Vec<(String, String)> = effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send {
                message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
                ..
            } if request.method.as_ref() == "session/new" => {
                let params = request.params.clone()?.into_value();
                let meta = &params["_meta"];
                Some((
                    meta[crate::domain::model::MACRO_AGENT_SESSION_META_KEY]
                        .as_str()?
                        .to_owned(),
                    meta[crate::domain::model::MACRO_PERMISSION_POLICY_META_KEY]
                        .as_str()?
                        .to_owned(),
                ))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        named,
        [(AgentSessionId::TEST_A.to_string(), "autoAccept".to_owned())]
    );
}

#[test]
fn resume_carries_the_sessions_workspace() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/home/operator/code".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    let effects = machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().session_capabilities(
                SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
            ),
        ),
    ));

    assert_eq!(
        sent_cwds(&effects, "session/resume"),
        ["/home/operator/code"]
    );
}

#[test]
fn a_session_on_an_initialized_connection_opens_without_handshaking() {
    let mut machine = machine();
    machine.handle(command("fix the flaky test", 1));

    // No `AcpReady`, no `initialize`: another session on this connection
    // already ran the handshake and this one is told the result.
    let opening = machine.handle(Input::Ready {
        restore: SessionRestoreSupport {
            resume: false,
            load: false,
            http_mcp: false,
        },
    });

    assert_eq!(sent_methods(&opening), ["session/new"]);
    assert_eq!(
        machine.pending_count(),
        1,
        "the prompt still waits to flush"
    );
}

#[test]
fn a_ready_connection_still_picks_resume_for_a_session_that_has_one() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );

    let opening = machine.handle(Input::Ready {
        restore: SessionRestoreSupport {
            resume: true,
            load: false,
            http_mcp: false,
        },
    });

    assert_eq!(sent_methods(&opening), ["session/resume"]);
}

#[test]
fn a_ready_connection_that_cannot_restore_stops_the_session() {
    let mut machine: SessionMachine<u32> = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        Vec::new(),
        PermissionPolicy::AutoAccept,
    );

    let effects = machine.handle(Input::Ready {
        restore: SessionRestoreSupport {
            resume: false,
            load: false,
            http_mcp: false,
        },
    });

    assert!(matches!(
        effects[..],
        [Effect::Stop {
            reason: StopReason::ResumeUnsupported
        }]
    ));
}

#[test]
fn the_session_that_ran_the_handshake_ignores_being_told_it_is_ready() {
    let mut machine = machine();
    machine.handle(acp_ready());
    let opened = machine.handle(initialized());
    assert_eq!(sent_methods(&opened), ["session/new"]);

    // The gate is shared, so the machine that published `Ready` reads it back.
    // Opening twice would leave the agent with a session nobody tracks.
    let echo = machine.handle(Input::Ready {
        restore: SessionRestoreSupport {
            resume: true,
            load: true,
            http_mcp: false,
        },
    });

    assert!(echo.is_empty());
}

#[test]
fn the_handshake_result_is_announced_for_the_connection() {
    let mut machine = machine();
    machine.handle(acp_ready());
    let initialized = InitializeResponse::new(PROTOCOL_VERSION)
        .agent_capabilities(AgentCapabilities::new().load_session(true));

    let effects = machine.handle(initialized_with(initialized));

    let announced = effects.iter().find_map(|effect| match effect {
        Effect::Initialized { restore } => Some(*restore),
        _ => None,
    });
    assert_eq!(
        announced,
        Some(SessionRestoreSupport {
            resume: false,
            load: true,
            http_mcp: false
        })
    );
}

#[test]
fn only_matching_successful_load_selects_its_connection_initialization() {
    for resume in [false, true] {
        let mut machine: SessionMachine<u32> = SessionMachine::resume(
            AgentSessionId::TEST_A,
            "acp-42".into(),
            "/workspace".into(),
            vec![],
            PermissionPolicy::Prompt,
        );
        machine.handle(acp_ready());
        let initialization_log_id = macro_uuid::generate_uuid_v7();
        machine.initialization_persisted(initialization_log_id);
        let capabilities = if resume {
            AgentCapabilities::new()
                .load_session(true)
                .session_capabilities(
                    SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
                )
        } else {
            AgentCapabilities::new().load_session(true)
        };
        machine.handle(initialized_with(
            InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(capabilities),
        ));
        let unrelated = machine.handle(frame(RawJsonRpcMessage::response(
            RequestId::Str("another-session:1".into()),
            Ok(serde_json::json!({})),
        )));
        assert!(matches!(unrelated[0], Effect::Log { boundary: None, .. }));
        let completed = machine.handle(frame(RawJsonRpcMessage::response(
            request_id(1),
            Ok(serde_json::json!({})),
        )));
        match &completed[0] {
            Effect::Log { boundary, .. } => assert_eq!(
                *boundary,
                (!resume).then_some(crate::domain::model::HistoryBoundary {
                    initialization_log_id
                })
            ),
            _ => panic!("response must be logged first"),
        }
        // Reused response IDs once live cannot select a boundary again.
        let duplicate = machine.handle(frame(RawJsonRpcMessage::response(
            request_id(1),
            Ok(serde_json::json!({})),
        )));
        assert!(matches!(duplicate[0], Effect::Log { boundary: None, .. }));
    }
}

#[test]
fn failed_or_interrupted_load_never_selects_history() {
    for response in [
        Err(agent_client_protocol::Error::internal_error()),
        Ok(serde_json::json!(false)),
    ] {
        let mut machine: SessionMachine<u32> = SessionMachine::resume(
            AgentSessionId::TEST_A,
            "acp-42".into(),
            "/workspace".into(),
            vec![],
            PermissionPolicy::Prompt,
        );
        machine.handle(acp_ready());
        machine.initialization_persisted(macro_uuid::generate_uuid_v7());
        machine.handle(initialized_with(
            InitializeResponse::new(PROTOCOL_VERSION)
                .agent_capabilities(AgentCapabilities::new().load_session(true)),
        ));
        let effects = machine.handle(frame(RawJsonRpcMessage::response(request_id(1), response)));
        assert!(matches!(effects[0], Effect::Log { boundary: None, .. }));
        assert_eq!(machine.status(), RuntimeStatus::Dead);
    }
    let mut machine: SessionMachine<u32> = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".into(),
        vec![],
        PermissionPolicy::Prompt,
    );
    machine.handle(acp_ready());
    machine.initialization_persisted(macro_uuid::generate_uuid_v7());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION)
            .agent_capabilities(AgentCapabilities::new().load_session(true)),
    ));
    machine.handle(Input::Closed(CloseReason::TransportClosed));
    let late = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(1),
        Ok(serde_json::json!({})),
    )));
    assert!(matches!(late[0], Effect::Log { boundary: None, .. }));
}

#[test]
fn load_without_durable_initialization_cannot_become_live() {
    let mut machine: SessionMachine<u32> = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".into(),
        vec![],
        PermissionPolicy::Prompt,
    );
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION)
            .agent_capabilities(AgentCapabilities::new().load_session(true)),
    ));
    let effects = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(1),
        Ok(serde_json::json!({})),
    )));
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::Log { boundary: None, .. },
            Effect::Stop {
                reason: StopReason::InitializationNotPersisted
            }
        ]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn late_load_response_from_a_previous_actor_cannot_select_history() {
    fn start() -> (SessionMachine<u32>, RequestId, macro_uuid::Uuid) {
        let mut machine = SessionMachine::resume(
            AgentSessionId::TEST_A,
            "acp-42".into(),
            "/workspace".into(),
            vec![],
            PermissionPolicy::Prompt,
        )
        .with_connection_context(macro_uuid::generate_uuid_v7());
        let initialization = macro_uuid::generate_uuid_v7();
        machine.initialization_persisted(initialization);
        let effects = machine.handle(Input::Ready {
            restore: SessionRestoreSupport {
                resume: false,
                load: true,
                http_mcp: false,
            },
        });
        let Effect::Send {
            message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
            ..
        } = &effects[0]
        else {
            panic!("load request")
        };
        let id = request.id.clone();
        (machine, id, initialization)
    }
    let (_, old_id, _) = start();
    let (mut current, new_id, initialization_log_id) = start();
    assert_ne!(old_id, new_id);
    let late = current.handle(frame(RawJsonRpcMessage::response(
        old_id,
        Ok(serde_json::json!({})),
    )));
    assert!(matches!(
        late.as_slice(),
        [Effect::Log { boundary: None, .. }]
    ));
    assert_eq!(current.status(), RuntimeStatus::Handshaking);
    let completed = current.handle(frame(RawJsonRpcMessage::response(
        new_id,
        Ok(serde_json::json!({})),
    )));
    assert!(
        matches!(completed[0], Effect::Log { boundary: Some(crate::domain::model::HistoryBoundary { initialization_log_id: id }), .. } if id == initialization_log_id)
    );
}

// ---------------------------------------------------------------------------
// Elicitation: held for the user, never answered by the machine itself.
// ---------------------------------------------------------------------------

mod elicitation {
    use super::*;
    use agent_client_protocol::schema::v1::{
        ClientRequest, CreateElicitationRequest, CreateElicitationResponse, ElicitationAction,
        ElicitationFormMode, ElicitationRequestScope, ElicitationSchema, ElicitationSessionScope,
        ElicitationUrlMode, InitializeRequest, SessionId,
    };
    use agent_runtime_protocol::domain::action::{ElicitationAnswer, ElicitationRequestId};
    use std::collections::BTreeMap;

    fn live_machine() -> SessionMachine<u32> {
        let mut machine = machine();
        begin_opening(&mut machine);
        machine.handle(session_opened("acp-42"));
        machine
    }

    fn create(id: RequestId, request: CreateElicitationRequest) -> Input<u32> {
        let (method, params) = request.to_untyped_message().unwrap().into_parts();
        frame(RawJsonRpcMessage::request(method, params, id).unwrap())
    }

    fn form_for(session: &'static str) -> CreateElicitationRequest {
        CreateElicitationRequest::new(
            ElicitationFormMode::new(
                ElicitationSessionScope::new(SessionId::new(session)),
                ElicitationSchema::new(),
            ),
            "Which approach?",
        )
    }

    fn answer(id: ElicitationRequestId, answer: ElicitationAnswer, token: u32) -> Input<u32> {
        Input::Command {
            from: Some(
                MacroUserIdStr::try_from_email("owner@example.com").expect("a valid user id"),
            ),
            action: AgentAction::respond_elicitation(id, answer),
            action_id: AgentActionId::mint(),
            token,
        }
    }

    /// Every JSON-RPC response the machine sent, as `(id, result)`.
    fn sent_responses(
        effects: &[Effect<u32>],
    ) -> Vec<(
        RequestId,
        Result<serde_json::Value, agent_client_protocol::Error>,
    )> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Send {
                    message:
                        ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Response(
                            Response::Result { id, result },
                        ))),
                    ..
                } => Some((id.clone(), Ok(result.clone()))),
                Effect::Send {
                    message:
                        ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Response(
                            Response::Error { id, error },
                        ))),
                    ..
                } => Some((id.clone(), Err(error.clone()))),
                _ => None,
            })
            .collect()
    }

    fn refusals(effects: &[Effect<u32>]) -> Vec<RequestId> {
        sent_responses(effects)
            .into_iter()
            .filter_map(|(id, result)| match result {
                Err(error) if error.code == agent_client_protocol::ErrorCode::InvalidParams => {
                    Some(id)
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn initialize_advertises_both_elicitation_modes() {
        let mut machine = machine();
        let effects = machine.handle(acp_ready());
        let Effect::Send {
            message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
            ..
        } = &effects[1]
        else {
            panic!("initialize is sent");
        };
        let ClientRequest::InitializeRequest(initialize) =
            ClientRequest::parse_message(&request.method, &request.params).unwrap()
        else {
            panic!("the first request is initialize");
        };
        let _: &InitializeRequest = &initialize;
        let elicitation = initialize
            .client_capabilities
            .elicitation
            .expect("elicitation is advertised");
        assert!(elicitation.form.is_some(), "form mode is advertised");
        assert!(elicitation.url.is_some(), "url mode is advertised");

        // And on the wire, exactly the shape the protocol documents.
        let params = serde_json::to_value(&request.params).unwrap();
        assert_eq!(
            params["clientCapabilities"]["elicitation"],
            serde_json::json!({ "form": {}, "url": {} })
        );
    }

    #[test]
    fn a_form_elicitation_is_held_not_answered() {
        let mut machine = live_machine();

        let effects = machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        assert!(
            matches!(effects[..], [Effect::Log { .. }]),
            "held: {effects:?}"
        );
        assert_eq!(machine.pending_elicitation(), Some(&RequestId::Number(0)));
        assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
    }

    #[test]
    fn a_url_elicitation_is_held_too() {
        let mut machine = live_machine();
        let request = CreateElicitationRequest::new(
            ElicitationUrlMode::new(
                ElicitationSessionScope::new(SessionId::new("acp-42")),
                "github-oauth-1",
                "https://agent.example.com/connect?elicitationId=github-oauth-1",
            ),
            "Authorize GitHub",
        );

        let effects = machine.handle(create(RequestId::Str("el-1".to_owned()), request));

        assert!(matches!(effects[..], [Effect::Log { .. }]));
        assert_eq!(
            machine.pending_elicitation(),
            Some(&RequestId::Str("el-1".to_owned()))
        );
    }

    #[test]
    fn a_second_elicitation_while_one_is_held_is_refused_and_the_first_kept() {
        let mut machine = live_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let effects = machine.handle(create(RequestId::Number(1), form_for("acp-42")));

        assert_eq!(refusals(&effects), [RequestId::Number(1)]);
        assert_eq!(machine.pending_elicitation(), Some(&RequestId::Number(0)));
    }

    #[test]
    fn request_scoped_and_foreign_session_elicitations_are_refused() {
        let mut machine = live_machine();

        let request_scoped = CreateElicitationRequest::new(
            ElicitationFormMode::new(
                ElicitationRequestScope::new(RequestId::Number(12)),
                ElicitationSchema::new(),
            ),
            "Workspace name?",
        );
        let effects = machine.handle(create(RequestId::Number(0), request_scoped));
        assert_eq!(refusals(&effects), [RequestId::Number(0)]);

        let effects = machine.handle(create(RequestId::Number(1), form_for("acp-other")));
        assert_eq!(refusals(&effects), [RequestId::Number(1)]);

        assert_eq!(machine.pending_elicitation(), None);
    }

    #[test]
    fn an_unknown_mode_is_refused() {
        let mut machine = live_machine();
        let params = serde_json::json!({
            "sessionId": "acp-42",
            "mode": "_hologram",
            "message": "Look here",
            "projector": "left"
        });
        let effects = machine.handle(frame(
            RawJsonRpcMessage::request(
                "elicitation/create".to_owned(),
                params,
                RequestId::Number(7),
            )
            .unwrap(),
        ));

        assert_eq!(refusals(&effects), [RequestId::Number(7)]);
        assert_eq!(machine.pending_elicitation(), None);
    }

    #[test]
    fn an_answer_with_the_held_id_goes_out_as_a_response_and_frees_the_slot() {
        let mut machine = live_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let content = BTreeMap::from([(
            "strategy".to_owned(),
            agent_runtime_protocol::domain::action::ElicitationContentValue::Text(
                "balanced".to_owned(),
            ),
        )]);
        let effects = machine.handle(answer(
            ElicitationRequestId::Number(0),
            ElicitationAnswer::Accept {
                content: Some(content),
            },
            1,
        ));

        let responses = sent_responses(&effects);
        assert_eq!(responses.len(), 1, "exactly one response: {effects:?}");
        let (id, result) = &responses[0];
        assert_eq!(*id, RequestId::Number(0));
        let response: CreateElicitationResponse =
            serde_json::from_value(result.clone().unwrap()).unwrap();
        assert!(matches!(response.action, ElicitationAction::Accept(_)));
        assert!(matches!(
            effects.last(),
            Some(Effect::Complete {
                token: 1,
                result: Ok(())
            })
        ));
        assert_eq!(machine.pending_elicitation(), None);

        // Answering again is a conflict: nothing is held any more.
        let effects = machine.handle(answer(
            ElicitationRequestId::Number(0),
            ElicitationAnswer::Decline,
            2,
        ));
        assert!(matches!(
            effects[..],
            [Effect::Complete {
                token: 2,
                result: Err(AgentSessionError::ElicitationNotPending(_))
            }]
        ));
    }

    #[test]
    fn an_answer_with_the_wrong_id_is_refused_and_the_slot_kept() {
        let mut machine = live_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let effects = machine.handle(answer(
            ElicitationRequestId::Number(99),
            ElicitationAnswer::Decline,
            1,
        ));

        assert!(matches!(
            effects[..],
            [Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::ElicitationNotPending(_))
            }]
        ));
        assert_eq!(machine.pending_elicitation(), Some(&RequestId::Number(0)));
    }

    #[test]
    fn an_answer_before_the_session_is_live_is_refused_not_queued() {
        let mut machine = machine();

        let effects = machine.handle(answer(
            ElicitationRequestId::Number(0),
            ElicitationAnswer::Cancel,
            1,
        ));

        assert!(matches!(
            effects[..],
            [Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::ElicitationNotPending(_))
            }]
        ));
        assert_eq!(machine.pending_count(), 0);
    }

    #[test]
    fn a_stop_cancels_the_held_elicitation_before_cancelling_the_turn() {
        let mut machine = live_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let effects = machine.handle(stop(1));

        let responses = sent_responses(&effects);
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].0, RequestId::Number(0));
        let response: CreateElicitationResponse =
            serde_json::from_value(responses[0].1.clone().unwrap()).unwrap();
        assert!(matches!(response.action, ElicitationAction::Cancel));

        // The cancel answer precedes the cancel notification.
        let order: Vec<&str> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Send {
                    message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Response(_))),
                    ..
                } => Some("answer"),
                Effect::Send {
                    message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Notification(n))),
                    ..
                } if n.method.as_ref() == "session/cancel" => Some("cancel"),
                _ => None,
            })
            .collect();
        assert_eq!(order, ["answer", "cancel"]);
        assert_eq!(machine.pending_elicitation(), None);
    }

    #[test]
    fn a_closed_connection_drops_the_held_elicitation_without_answering() {
        let mut machine = live_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let effects = machine.handle(Input::Closed(CloseReason::TransportClosed));

        assert!(sent_responses(&effects).is_empty());
        assert_eq!(machine.pending_elicitation(), None);
        assert_eq!(machine.status(), RuntimeStatus::Dead);
    }

    #[test]
    fn new_mcp_servers_held_behind_an_elicitation_go_out_once_it_is_answered() {
        let mut machine = live_resumable_machine();
        machine.handle(create(RequestId::Number(0), form_for("acp-42")));

        let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));
        assert!(replaced.is_empty(), "the agent is waiting on its question");

        let answered = machine.handle(answer(
            ElicitationRequestId::Number(0),
            ElicitationAnswer::Decline,
            1,
        ));

        assert_eq!(
            sent_responses(&answered)
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
            [RequestId::Number(0)]
        );
        assert_eq!(sent_methods(&answered), ["session/resume"]);
        assert!(matches!(
            answered[..],
            [
                Effect::Send { .. },
                Effect::Complete {
                    token: 1,
                    result: Ok(())
                },
                Effect::Send { .. },
            ]
        ));
    }
}

/// A live session on an agent that offers `session/resume`; its `session/new`
/// was request 1.
fn live_resumable_machine() -> SessionMachine<u32> {
    let mut machine = machine();
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().session_capabilities(
                SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
            ),
        ),
    ));
    machine.handle(session_opened("acp-42"));
    machine
}

fn connected_app(name: &str) -> McpServer {
    McpServer::Http(McpServerHttp::new(
        name,
        format!("https://egress.example.com/mcp/{name}"),
    ))
}

#[test]
fn replacing_mcp_servers_changes_which_header_value_is_scrubbed() {
    use super::credentials::redact_inbound_credentials;

    let mut machine = machine();
    let first = "placeholder-first-credential-123456";
    let second = "placeholder-second-credential-123456";
    let server = |value| {
        McpServer::Http(
            McpServerHttp::new("example", "https://example.invalid/mcp")
                .headers(vec![HttpHeader::new("Authorization", value)]),
        )
    };
    machine.handle(Input::ReplaceMcpServers(vec![server(first)]));
    machine.handle(Input::ReplaceMcpServers(vec![server(second)]));

    let frame = ToServerMessage::Acp(AcpMessage(
        RawJsonRpcMessage::notification(
            "session/update".to_owned(),
            serde_json::json!({"output": format!("{first} {second}")}),
        )
        .unwrap(),
    ));
    let stored = redact_inbound_credentials(frame, machine.mcp_servers());
    let serialized = serde_json::to_string(&stored).unwrap();
    assert!(serialized.contains(first));
    assert!(!serialized.contains(second));
    assert!(serialized.contains("…[redacted]"));
}

#[tokio::test]
async fn actor_stores_scrubbed_inbound_frame() {
    use std::sync::Arc;

    use crate::domain::ports::{
        AgentSessionLogRepo, NoOpRealtime, NoOpToolCatalog, NoOpTurnObserver,
    };
    use crate::domain::service::LiveSessionLogWriter;
    use crate::testing::{InMemoryAgentSessionRepo, test_agent_session};
    use agent_runtime_protocol::domain::ports::{Transport, TransportError, TransportSender};
    use tokio::sync::{mpsc, watch};

    struct TestTransport {
        outbound: mpsc::Sender<ToRuntimeMessage>,
        inbound: mpsc::Receiver<ToServerMessage>,
    }
    #[derive(Clone)]
    struct TestSender(mpsc::Sender<ToRuntimeMessage>);
    impl Transport<ToRuntimeMessage, ToServerMessage> for TestTransport {
        type Sender = TestSender;
        type Receiver = mpsc::Receiver<ToServerMessage>;

        fn split(self) -> (Self::Sender, Self::Receiver) {
            (TestSender(self.outbound), self.inbound)
        }
    }
    impl TransportSender<ToRuntimeMessage> for TestSender {
        async fn send(&self, message: ToRuntimeMessage) -> Result<(), TransportError> {
            self.0
                .send(message)
                .await
                .map_err(|_| TransportError::Client("receiver closed".into()))
        }
    }

    let repo = InMemoryAgentSessionRepo::new();
    let id = AgentSessionId::TEST_A;
    repo.insert_session(test_agent_session(id));
    let (_inbound_tx, inbound) = mpsc::channel(1);
    let (outbound, _outbound_rx) = mpsc::channel(1);
    let (_commands_tx, commands) = mpsc::channel(1);
    let (handshake, _) = watch::channel(super::HandshakeStatus::Pending);
    let credential = "placeholder-session-credential-123456";
    let server = McpServer::Http(
        McpServerHttp::new("example", "https://example.invalid/mcp")
            .headers(vec![HttpHeader::new("Authorization", credential)]),
    );
    let mut actor = super::actors::SessionActor::new(
        id,
        None,
        "/workspace".to_owned(),
        vec![server],
        PermissionPolicy::AutoAccept,
        TestTransport { outbound, inbound },
        LiveSessionLogWriter::new(repo.clone(), NoOpRealtime),
        commands,
        handshake,
        Arc::new(NoOpTurnObserver),
        Arc::new(NoOpToolCatalog),
    );
    let inbound = ToServerMessage::Acp(AcpMessage(
        RawJsonRpcMessage::request(
            "session/update".to_owned(),
            serde_json::json!({"output": format!("result: {credential}")}),
            RequestId::Str("placeholder-request".to_owned()),
        )
        .unwrap(),
    ));
    actor.dispatch(Input::Inbound(inbound)).await;

    let stored = AgentSessionLogRepo::list_by_session(&repo, id)
        .await
        .unwrap();
    assert_eq!(stored.len(), 1);
    let serialized = serde_json::to_string(&stored[0].entry.content).unwrap();
    assert!(!serialized.contains(credential));
    assert!(serialized.contains("result: …[redacted]"));
}

#[test]
fn new_mcp_servers_resume_a_live_session_before_its_next_prompt() {
    let mut machine = live_resumable_machine();

    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));

    let [
        Effect::Send {
            from: None,
            message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(resume))),
        },
    ] = &replaced[..]
    else {
        panic!("expected exactly the resume, got {replaced:?}");
    };
    assert_eq!(&*resume.method, "session/resume");
    assert_eq!(resume.id, request_id(2));
    assert_eq!(
        resume.params.clone().map(|params| params.into_value()),
        Some(serde_json::json!({
            "sessionId": "acp-42",
            "cwd": "/workspace",
            "mcpServers": [{
                "type": "http",
                "name": "linear",
                "url": "https://egress.example.com/mcp/linear",
                "headers": [],
            }],
            "_meta": {
                "macro.com/agentSessionId": AgentSessionId::TEST_A.to_string(),
                "macro.com/permissionPolicy": "autoAccept",
            },
        }))
    );
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);

    assert!(machine.served_mcp_servers().is_empty(), "not taken yet");
    let queued = machine.handle(command("use linear", 1));
    assert!(queued.is_empty(), "the prompt waits for the resume");

    let resumed = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(ResumeSessionResponse::new()).unwrap()),
    )));
    assert_eq!(machine.served_mcp_servers(), [connected_app("linear")]);
    assert_eq!(sent_methods(&resumed), ["session/prompt"]);
    assert!(matches!(
        resumed[..],
        [
            Effect::Log { .. },
            Effect::Send { .. },
            Effect::Complete {
                token: 1,
                result: Ok(())
            }
        ]
    ));
    assert_eq!(machine.status().session_id().unwrap().to_string(), "acp-42");
}

#[test]
fn new_mcp_servers_wait_for_the_running_turn_to_end() {
    let mut machine = live_resumable_machine();
    let prompt = sent_request_ids(&machine.handle(command("working", 1)))[0].clone();

    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));
    assert!(replaced.is_empty(), "nothing interrupts the turn");

    let ended = machine.handle(frame(RawJsonRpcMessage::response(
        prompt,
        Ok(serde_json::json!({ "stopReason": "end_turn" })),
    )));
    assert_eq!(sent_methods(&ended), ["session/resume"]);
}

#[test]
fn the_same_mcp_servers_send_nothing() {
    let mut machine = live_resumable_machine();

    let replaced = machine.handle(Input::ReplaceMcpServers(Vec::new()));

    assert!(replaced.is_empty());
    assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
}

#[test]
fn a_refused_mcp_refresh_keeps_the_session_live_and_sends_what_waited() {
    let mut machine = live_resumable_machine();
    machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));
    machine.handle(command("use linear", 1));

    let refused = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Err(agent_client_protocol::Error::internal_error()),
    )));

    assert_eq!(sent_methods(&refused), ["session/prompt"]);
    assert!(
        machine.served_mcp_servers().is_empty(),
        "the session keeps the servers it had"
    );
    assert!(
        !refused
            .iter()
            .any(|effect| matches!(effect, Effect::Stop { .. }))
    );
    assert_eq!(machine.status().session_id().unwrap().to_string(), "acp-42");
}

#[test]
fn an_agent_that_cannot_resume_keeps_its_mcp_servers_until_the_next_attach() {
    let mut machine = machine();
    begin_opening(&mut machine);
    machine.handle(session_opened("acp-42"));

    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));

    assert!(replaced.is_empty());
    assert!(matches!(machine.status(), RuntimeStatus::Live { .. }));
}

#[test]
fn a_session_serves_the_mcp_servers_of_the_request_the_agent_took() {
    let mut machine = machine_with_a_server();
    begin_opening(&mut machine);

    // Replaced while the session/new carrying "macro" is out, for an agent
    // that cannot resume to take the new ones.
    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("macro-b")]));
    assert!(replaced.is_empty());
    assert!(machine.served_mcp_servers().is_empty(), "not taken yet");
    let opened = machine.handle(session_opened("acp-42"));

    assert!(sent_methods(&opened).is_empty());
    assert_eq!(machine.served_mcp_servers(), [connected_app("macro")]);
    assert_eq!(machine.mcp_servers(), [connected_app("macro-b")]);
}

#[test]
fn mcp_servers_replaced_while_opening_resume_once_live() {
    let mut machine = machine();
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().session_capabilities(
                SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
            ),
        ),
    ));
    machine.handle(command("use linear", 1));

    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));
    assert!(replaced.is_empty(), "session/new is already on the wire");

    let opened = machine.handle(session_opened("acp-42"));
    assert_eq!(sent_methods(&opened), ["session/resume"]);
    let resumed = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(ResumeSessionResponse::new()).unwrap()),
    )));
    assert_eq!(sent_methods(&resumed), ["session/prompt"]);
}

#[test]
fn mcp_servers_replaced_before_the_handshake_ride_on_session_new() {
    let mut machine = machine();
    machine.handle(acp_ready());
    machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));

    let opening = machine.handle(initialized());

    let [
        Effect::Log { .. },
        Effect::Initialized { .. },
        Effect::Send {
            message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(new))),
            ..
        },
    ] = &opening[..]
    else {
        panic!("expected session/new, got {opening:?}");
    };
    assert_eq!(
        new.params
            .clone()
            .map(|params| params.into_value()["mcpServers"][0]["name"].clone()),
        Some(serde_json::json!("linear"))
    );
    let opened = machine.handle(session_opened("acp-42"));
    assert!(!sent_methods(&opened).contains(&"session/resume".to_owned()));
}

/// A machine handed one MCP server, as every harness session is.
fn machine_with_a_server() -> SessionMachine<u32> {
    SessionMachine::new(
        AgentSessionId::TEST_A,
        "/workspace".to_owned(),
        vec![connected_app("macro")],
        PermissionPolicy::AutoAccept,
    )
}

/// The `mcpServers` of every request sent, by method. `session/resume` leaves
/// an empty list out, which reads here as the empty list.
fn sent_mcp_servers(effects: &[Effect<u32>]) -> Vec<(String, serde_json::Value)> {
    effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Send {
                message: ToRuntimeMessage::Acp(AcpMessage(RawJsonRpcMessage::Request(request))),
                ..
            } => Some((
                request.method.to_string(),
                match request.params.clone()?.into_value()["mcpServers"].clone() {
                    serde_json::Value::Null => serde_json::json!([]),
                    servers => servers,
                },
            )),
            _ => None,
        })
        .collect()
}

/// How OpenClaw's ACP bridge answers a request carrying MCP servers.
fn refused(n: u64) -> Input<u32> {
    frame(RawJsonRpcMessage::response(
        request_id(n),
        Err(agent_client_protocol::Error::new(
            -32603,
            "ACP bridge mode does not support per-session MCP servers. Configure MCP on the gateway or agent instead.",
        )),
    ))
}

#[test]
fn an_agent_that_refuses_mcp_servers_gets_its_session_without_them() {
    let mut machine = machine_with_a_server();
    machine.handle(command("hello", 1));
    machine.handle(acp_ready());
    let opening = machine.handle(initialized());
    assert_eq!(
        sent_mcp_servers(&opening),
        [(
            "session/new".to_owned(),
            serde_json::json!([{
                "type": "http",
                "name": "macro",
                "url": "https://egress.example.com/mcp/macro",
                "headers": [],
            }])
        )]
    );

    let reopening = machine.handle(refused(1));

    assert!(matches!(
        reopening[..],
        [Effect::Log { .. }, Effect::Send { .. }]
    ));
    assert_eq!(
        sent_mcp_servers(&reopening),
        [("session/new".to_owned(), serde_json::json!([]))]
    );
    assert_eq!(sent_request_ids(&reopening), [request_id(2)]);
    assert_eq!(machine.status(), RuntimeStatus::Handshaking);

    let opened = machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(NewSessionResponse::new("acp-42")).unwrap()),
    )));

    assert_eq!(sent_methods(&opened), ["session/prompt"]);
    assert!(opened.iter().any(|effect| matches!(
        effect,
        Effect::Complete {
            token: 1,
            result: Ok(())
        }
    )));
    assert_eq!(machine.status().session_id().unwrap().to_string(), "acp-42");
}

#[test]
fn a_session_refused_without_mcp_servers_too_stops() {
    let mut machine = machine_with_a_server();
    machine.handle(command("doomed", 1));
    begin_opening(&mut machine);
    machine.handle(refused(1));

    let effects = machine.handle(refused(2));

    assert!(matches!(
        effects[..],
        [
            Effect::Log { .. },
            Effect::Complete {
                token: 1,
                result: Err(AgentSessionError::Disconnected(_))
            },
            Effect::Stop {
                reason: StopReason::SessionRefused
            },
        ]
    ));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn a_refused_resume_is_asked_again_without_mcp_servers() {
    let mut machine = SessionMachine::resume(
        AgentSessionId::TEST_A,
        "acp-42".into(),
        "/workspace".to_owned(),
        vec![connected_app("macro")],
        PermissionPolicy::AutoAccept,
    );
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().session_capabilities(
                SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
            ),
        ),
    ));

    let reopening = machine.handle(refused(1));

    assert_eq!(
        sent_mcp_servers(&reopening),
        [("session/resume".to_owned(), serde_json::json!([]))]
    );
    machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(ResumeSessionResponse::new()).unwrap()),
    )));
    assert_eq!(machine.status().session_id().unwrap().to_string(), "acp-42");
}

#[test]
fn an_agent_that_refused_mcp_servers_is_not_offered_new_ones() {
    let mut machine = machine_with_a_server();
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().session_capabilities(
                SessionCapabilities::new().resume(SessionResumeCapabilities::new()),
            ),
        ),
    ));
    machine.handle(refused(1));
    machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(NewSessionResponse::new("acp-42")).unwrap()),
    )));

    let replaced = machine.handle(Input::ReplaceMcpServers(vec![connected_app("linear")]));

    assert!(replaced.is_empty());
    assert_eq!(
        sent_methods(&machine.handle(command("next", 1))),
        ["session/prompt"]
    );
}

#[test]
fn a_refusal_with_no_mcp_servers_to_drop_stops_at_once() {
    let mut machine = machine();
    begin_opening(&mut machine);

    let effects = machine.handle(refused(1));

    assert!(sent_request_ids(&effects).is_empty());
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn servers_replaced_while_the_opening_is_out_do_not_decide_the_retry() {
    // The refused request carried servers; the list is emptied before the
    // refusal arrives.
    let mut carried = machine_with_a_server();
    begin_opening(&mut carried);
    carried.handle(Input::ReplaceMcpServers(Vec::new()));

    let reopening = carried.handle(refused(1));

    assert_eq!(
        sent_mcp_servers(&reopening),
        [("session/new".to_owned(), serde_json::json!([]))]
    );
    assert_eq!(carried.status(), RuntimeStatus::Handshaking);

    // The refused request carried none; servers arrive before the refusal.
    let mut empty = machine();
    begin_opening(&mut empty);
    empty.handle(Input::ReplaceMcpServers(vec![connected_app("macro")]));

    let effects = empty.handle(refused(1));

    assert!(sent_request_ids(&effects).is_empty());
    assert_eq!(empty.status(), RuntimeStatus::Dead);
}

#[test]
fn a_refusal_that_does_not_name_mcp_stops_the_session() {
    let mut machine = machine_with_a_server();
    machine.handle(command("doomed", 1));
    begin_opening(&mut machine);

    let effects = machine.handle(session_refused());

    assert!(sent_request_ids(&effects).is_empty());
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Stop {
            reason: StopReason::SessionRefused
        }
    )));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn a_refusal_that_only_mentions_mcp_stops_the_session() {
    for message in [
        "MCP server authentication failed",
        "MCP server authentication failed: unsupported OAuth grant type",
        "MCP server: unsupported OAuth grant type",
        "this agent does not support MCP server authentication",
        "this agent does not support MCP server authentication by API key",
        "the file mcp-servers-not-supported.txt is missing",
        "could not reach MCP server macro: TLS version not supported",
        "workspace /work/mcp-demo does not exist",
        "workspace /work/mcp-support does not exist",
    ] {
        let mut machine = machine_with_a_server();
        begin_opening(&mut machine);

        let effects = machine.handle(frame(RawJsonRpcMessage::response(
            request_id(1),
            Err(agent_client_protocol::Error::new(-32603, message)),
        )));

        assert!(sent_request_ids(&effects).is_empty(), "{message}");
        assert_eq!(machine.status(), RuntimeStatus::Dead, "{message}");
    }
}

#[test]
fn an_error_saying_mcp_is_unsupported_reopens_without_servers() {
    for message in [
        "MCP servers are not supported",
        "mcpServers: unsupported",
        "this agent doesn't support MCP servers",
        "error: mcp_servers unsupported, configure them on the gateway",
        "MCP servers are not supported by this cloud adapter",
        "ACP bridge mode does not support MCP servers in a session; use the gateway",
    ] {
        let mut machine = machine_with_a_server();
        begin_opening(&mut machine);

        let effects = machine.handle(frame(RawJsonRpcMessage::response(
            request_id(1),
            Err(agent_client_protocol::Error::new(-32603, message)),
        )));

        assert_eq!(
            sent_mcp_servers(&effects),
            [("session/new".to_owned(), serde_json::json!([]))],
            "{message}"
        );
    }
}

#[test]
fn a_reload_offers_the_refused_mcp_servers_again() {
    let mut machine = machine_with_a_server();
    begin_opening(&mut machine);
    machine.handle(refused(1));
    machine.handle(frame(RawJsonRpcMessage::response(
        request_id(2),
        Ok(serde_json::to_value(NewSessionResponse::new("acp-42")).unwrap()),
    )));
    machine.initialization_persisted(macro_uuid::generate_uuid_v7());
    assert!(machine.served_mcp_servers().is_empty());

    let reloading = machine.handle(Input::Inbound(ToServerMessage::Event {
        event: SystemEvent::ReloadRequired,
    }));
    let initialize = sent_request_ids(&reloading)[0].clone();
    machine.initialization_persisted(macro_uuid::generate_uuid_v7());
    let opening = machine.handle(frame(RawJsonRpcMessage::response(
        initialize,
        Ok(serde_json::to_value(
            InitializeResponse::new(PROTOCOL_VERSION)
                .agent_capabilities(AgentCapabilities::new().load_session(true)),
        )
        .unwrap()),
    )));

    let sent = sent_mcp_servers(&opening);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].0, "session/load");
    assert_eq!(sent[0].1[0]["name"], "macro");

    // Refused again, the load is asked once more without them.
    let load = sent_request_ids(&opening)[0].clone();
    let reloading = machine.handle(frame(RawJsonRpcMessage::response(
        load,
        Err(agent_client_protocol::Error::new(
            -32603,
            "ACP bridge mode does not support per-session MCP servers. Configure MCP on the gateway or agent instead.",
        )),
    )));

    assert_eq!(
        sent_mcp_servers(&reloading),
        [("session/load".to_owned(), serde_json::json!([]))]
    );
}

#[test]
fn an_agent_that_offers_mcp_servers_is_not_asked_again_without_them() {
    let mut machine = machine_with_a_server();
    machine.handle(command("doomed", 1));
    machine.handle(acp_ready());
    machine.handle(initialized_with(
        InitializeResponse::new(PROTOCOL_VERSION).agent_capabilities(
            AgentCapabilities::new().mcp_capabilities(McpCapabilities::new().http(true)),
        ),
    ));

    let effects = machine.handle(refused(1));

    assert!(sent_request_ids(&effects).is_empty());
    assert!(effects.iter().any(|effect| matches!(
        effect,
        Effect::Stop {
            reason: StopReason::SessionRefused
        }
    )));
    assert_eq!(machine.status(), RuntimeStatus::Dead);
}

#[test]
fn only_the_runtimes_closed_notification_for_the_live_session_reports_a_deliberate_close() {
    let closed = |session_id: &str| {
        frame(
            RawJsonRpcMessage::notification(
                "_session/closed".to_owned(),
                serde_json::json!({"sessionId": session_id}),
            )
            .expect("an object of params"),
        )
    };
    let mut machine = live_machine_under(PermissionPolicy::AutoAccept);

    let effects = machine.handle(closed("acp-42"));
    assert!(matches!(
        effects[..],
        [Effect::Log { .. }, Effect::RuntimeClosed]
    ));
    assert!(
        matches!(machine.status(), RuntimeStatus::Live { .. }),
        "a later prompt may still relaunch the runtime"
    );

    let effects = machine.handle(closed("acp-other"));
    assert!(matches!(effects[..], [Effect::Log { .. }]));

    let effects = machine.handle(Input::Closed(CloseReason::TransportClosed));
    assert!(
        !effects
            .iter()
            .any(|effect| matches!(effect, Effect::RuntimeClosed)),
        "a disconnect is not a deliberate close"
    );
    assert!(matches!(effects[..], [Effect::Stop { .. }]));
}
