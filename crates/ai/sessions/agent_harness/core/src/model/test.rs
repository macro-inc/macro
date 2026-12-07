use super::*;
use bot_id::{CODEX_BOT_ID, CURSOR_BOT_ID};

const CREDENTIAL: &str = "Bearer placeholder-session-credential";

#[test]
fn acp_server_lists_remain_available_to_runtime_but_not_to_log_serialization() {
    use agent_egress_core::model::{CustomMcpServerKey, CustomMcpServerListing, McpServerSlug};
    use agent_runtime_protocol_core::schema::v0::ToRuntimeMessage;
    use agent_session_core::model::Message;

    for populated in [false, true] {
        let egress = SandboxEgress {
            base_url: "https://egress.example.test".to_owned(),
            session_token: "placeholder-session-credential".to_owned(),
            mcp_servers: if populated {
                vec![McpServerSlug::parse("calendar").unwrap()]
            } else {
                Vec::new()
            },
            custom_servers: if populated {
                vec![CustomMcpServerListing {
                    key: CustomMcpServerKey::for_url("https://custom.example.test/mcp"),
                    name: "custom".to_owned(),
                }]
            } else {
                Vec::new()
            },
        };
        let servers = egress.acp_servers();
        let names: Vec<&str> = servers
            .iter()
            .map(|server| match server {
                agent_client_protocol::schema::v1::McpServer::Http(server) => server.name.as_str(),
                _ => panic!("expected HTTP server"),
            })
            .collect();
        let expected = if populated {
            vec![
                "macro",
                "macro_internal",
                "macro-preview",
                "calendar",
                "custom",
            ]
        } else {
            vec!["macro", "macro_internal", "macro-preview"]
        };
        assert_eq!(names, expected);
        for server in &servers {
            let encoded = serde_json::to_string(server).unwrap();
            assert!(encoded.contains(CREDENTIAL));
        }

        let message: ToRuntimeMessage = serde_json::from_value(serde_json::json!({
            "type": "acp", "jsonrpc": "2.0", "id": 1, "method": "session/new",
            "params": {"cwd": "/workspace", "mcpServers": servers}
        }))
        .unwrap();
        let logged = serde_json::to_value(Message::ToRuntime(message)).unwrap();
        assert!(!logged.to_string().contains(CREDENTIAL));
        assert_eq!(
            logged["content"]["params"]["mcpServers"],
            serde_json::json!([])
        );
    }
}

#[test]
fn only_external_runtimes_prompt_by_default() {
    assert_eq!(
        AgentKind::External.default_permission_policy(),
        PermissionPolicy::Prompt
    );
    for managed in [
        AgentKind::SandboxedCoder,
        AgentKind::Cursor,
        AgentKind::CodexCloud,
        AgentKind::InMemory,
    ] {
        assert_eq!(
            managed.default_permission_policy(),
            PermissionPolicy::AutoAccept,
            "{managed:?} runs where approving on arrival is safe"
        );
    }
}

#[test]
fn bypass_requires_operator_opt_in_and_no_persona_refusal() {
    for allowed in [false, true] {
        for choice in [None, Some(false), Some(true)] {
            let expected = if allowed && choice != Some(false) {
                PermissionPolicy::AutoAccept
            } else {
                PermissionPolicy::Prompt
            };
            assert_eq!(resolve_permission_policy(allowed, choice), expected);
        }
    }
}

#[test]
fn builtin_runtimes_always_bypass_regardless_of_saved_agent_choice() {
    for kind in [
        AgentKind::InMemory,
        AgentKind::Cursor,
        AgentKind::CodexCloud,
        AgentKind::SandboxedCoder,
    ] {
        for auto_accept_permissions in [None, Some(false), Some(true)] {
            assert_eq!(
                PermissionPolicyConfig::Persona {
                    kind,
                    harness_allows_bypass: None,
                    auto_accept_permissions,
                }
                .resolve(),
                PermissionPolicy::AutoAccept
            );
        }
    }
}

#[test]
fn external_runtimes_require_registered_harness_consent_and_agent_choice() {
    for harness_allows_bypass in [None, Some(false), Some(true)] {
        for auto_accept_permissions in [None, Some(false), Some(true)] {
            assert_eq!(
                PermissionPolicyConfig::Persona {
                    kind: AgentKind::External,
                    harness_allows_bypass,
                    auto_accept_permissions,
                }
                .resolve(),
                if harness_allows_bypass == Some(true) && auto_accept_permissions != Some(false) {
                    PermissionPolicy::AutoAccept
                } else {
                    PermissionPolicy::Prompt
                }
            );
        }
    }
}

#[test]
fn registered_harness_limit_wins_over_runtime_kind_and_persona_choice() {
    for kind in [
        AgentKind::InMemory,
        AgentKind::Cursor,
        AgentKind::CodexCloud,
        AgentKind::SandboxedCoder,
        AgentKind::External,
    ] {
        assert_eq!(
            PermissionPolicyConfig::Persona {
                kind,
                harness_allows_bypass: Some(false),
                auto_accept_permissions: Some(true),
            }
            .resolve(),
            PermissionPolicy::Prompt
        );
    }
}

#[test]
fn first_party_cloud_kinds_own_a_fixed_harness_slug() {
    assert_eq!(AgentKind::Cursor.harness_slug(), Some("cursor"));
    assert_eq!(AgentKind::CodexCloud.harness_slug(), Some("codex-cloud"));
    assert_eq!(AgentKind::SandboxedCoder.harness_slug(), None);
    assert_eq!(AgentKind::InMemory.harness_slug(), None);
    assert_eq!(AgentKind::External.harness_slug(), None);

    // A create-path fallback that stamped the sandboxed-coder default is
    // corrected from the bot, not from the wrong slug it was handed.
    for (bot, slug) in [(CURSOR_BOT_ID, "cursor"), (CODEX_BOT_ID, "codex-cloud")] {
        assert_eq!(
            AgentKind::for_session(bot, "opencode")
                .unwrap()
                .harness_slug(),
            Some(slug),
            "{bot:?}"
        );
    }
}

/// The URL survives verbatim - it is what a session's row carries, and
/// what the egress proxy re-reads - and one that names no repository is
/// refused rather than repaired. The shapes themselves are the parser's
/// own tests, in `agent_egress`.
#[test]
fn a_session_repository_keeps_the_url_it_was_read_from() {
    let repository =
        SessionRepository::parse("https://github.com/macro-inc/macro.git").expect("a repo");
    assert_eq!(
        repository.as_str(),
        "https://github.com/macro-inc/macro.git"
    );

    for url in ["", "https://github.com/macro-inc", "not a url"] {
        assert_eq!(SessionRepository::parse(url), None, "accepted {url}");
    }
}

/// The in-memory runtime is the one that chats; everything else works in a
/// repository and is announced as a live chip.
#[test]
fn only_the_in_memory_runtime_is_not_a_coder() {
    assert!(!AgentKind::InMemory.is_coding());
    for coder in [
        AgentKind::SandboxedCoder,
        AgentKind::Cursor,
        AgentKind::CodexCloud,
        AgentKind::External,
    ] {
        assert!(coder.is_coding(), "{coder:?} has a repository to work in");
    }
}

/// The persona's choice wins; without one, the runtime's nature decides.
#[test]
fn a_persona_chooses_whether_it_codes_and_otherwise_follows_its_runtime() {
    for kind in [AgentKind::InMemory, AgentKind::External, AgentKind::Cursor] {
        assert!(is_coding_agent(Some(true), kind), "{kind:?}");
        assert!(!is_coding_agent(Some(false), kind), "{kind:?}");
        assert_eq!(is_coding_agent(None, kind), kind.is_coding(), "{kind:?}");
    }
}

#[test]
fn a_turn_with_text_answered_however_it_stopped() {
    for stop in [
        StopReason::EndTurn,
        StopReason::Cancelled,
        StopReason::Failed {
            message: "boom".to_owned(),
            notice: None,
        },
    ] {
        assert_eq!(
            ReplyOutcome::of_turn(&stop, Some("Here you go.".to_owned())),
            ReplyOutcome::Answered("Here you go.".to_owned()),
            "{stop:?}"
        );
    }
}

#[test]
fn a_silent_turn_is_told_by_how_it_stopped() {
    for (stop, expected) in [
        (StopReason::EndTurn, ReplyOutcome::Empty),
        (StopReason::MaxTokens, ReplyOutcome::Empty),
        (StopReason::Refusal, ReplyOutcome::Empty),
        (
            StopReason::Other {
                reason: "mystery".to_owned(),
            },
            ReplyOutcome::Empty,
        ),
        (StopReason::Cancelled, ReplyOutcome::Cancelled),
        (
            StopReason::Failed {
                message: "boom".to_owned(),
                notice: None,
            },
            ReplyOutcome::Failed,
        ),
    ] {
        assert_eq!(ReplyOutcome::of_turn(&stop, None), expected, "{stop:?}");
        assert_eq!(
            ReplyOutcome::of_turn(&stop, Some("  \n".to_owned())),
            expected,
            "blank text is no text: {stop:?}"
        );
    }
}

#[test]
fn a_resident_answers_anyone_while_its_owner_keeps_access() {
    let resident = |agent_owner_may_use, actor_may_use| RuntimeAccessFacts {
        runtime_name: "box".to_owned(),
        resident: true,
        agent_owner_may_use,
        actor_may_use,
    };
    assert!(resident(true, Some(false)).may_run());
    assert!(resident(true, None).may_run());
    assert!(!resident(false, Some(true)).may_run());
    assert!(!resident(false, None).may_run());
}

#[test]
fn a_coding_agent_runs_for_people_who_may_use_the_runtime_themselves() {
    let coding = |agent_owner_may_use, actor_may_use| RuntimeAccessFacts {
        runtime_name: "box".to_owned(),
        resident: false,
        agent_owner_may_use,
        actor_may_use,
    };
    assert!(coding(false, Some(true)).may_run());
    assert!(!coding(true, Some(false)).may_run());
    // A turn nobody prompted runs on its agent owner's authority.
    assert!(coding(true, None).may_run());
    assert!(!coding(false, None).may_run());
}

/// The prompter `command` decodes with, from a `Deliver` or `EditQueued`.
fn decoded_prompter(command: serde_json::Value) -> PrompterKind {
    match serde_json::from_value(command).unwrap() {
        HarnessCommand::Deliver(deliver) => deliver.prompter,
        HarnessCommand::EditQueued { prompter, .. } => prompter,
        other => panic!("decoded {other:?}"),
    }
}

/// A delivery naming a prompter this build doesn't know is a system turn's,
/// acting for nobody.
#[test]
fn a_delivery_with_an_unknown_prompter_reads_as_a_system_turns() {
    let command = serde_json::json!({"Deliver": {
        "id": AgentActionId::mint(),
        "action": AgentAction::prompt("approve the review"),
        "actor": "macro|owner@example.com",
        "announce": null,
        "prompter": "bogus",
    }});
    assert_eq!(decoded_prompter(command), PrompterKind::System);
}

/// A delivery from before the prompter was sent is a person's.
#[test]
fn a_delivery_without_a_prompter_reads_as_a_persons() {
    let command = serde_json::json!({"Deliver": {
        "id": AgentActionId::mint(),
        "action": AgentAction::prompt("approve the review"),
        "actor": "macro|owner@example.com",
        "announce": null,
    }});
    assert_eq!(decoded_prompter(command), PrompterKind::User);
}

/// An edit naming a prompter this build doesn't know is a system turn's.
#[test]
fn an_edit_with_an_unknown_prompter_reads_as_a_system_turns() {
    let command = serde_json::json!({"EditQueued": {
        "action_id": AgentActionId::mint(),
        "prompt": "approve the review",
        "actor": "macro|owner@example.com",
        "prompter": "bogus",
    }});
    assert_eq!(decoded_prompter(command), PrompterKind::System);
}

/// An edit from before the prompter was sent is a person's.
#[test]
fn an_edit_without_a_prompter_reads_as_a_persons() {
    let command = serde_json::json!({"EditQueued": {
        "action_id": AgentActionId::mint(),
        "prompt": "approve the review",
        "actor": "macro|owner@example.com",
    }});
    assert_eq!(decoded_prompter(command), PrompterKind::User);
}

#[test]
fn a_session_slug_resolves_its_runtime_and_a_blank_one_is_an_error() {
    let persona = BotId::new_from_uuid(Uuid::from_u128(0xa6e17));
    assert_eq!(
        AgentKind::for_session(persona, "cursor"),
        Ok(AgentKind::Cursor)
    );
    assert_eq!(
        AgentKind::for_session(persona, "macro-inmem"),
        Ok(AgentKind::InMemory)
    );
    assert_eq!(
        AgentKind::for_session(persona, "macrod"),
        Ok(AgentKind::External)
    );
    assert_eq!(
        AgentKind::for_session(persona, "opencode"),
        Ok(AgentKind::External)
    );
    assert_eq!(
        AgentKind::for_session(persona, "").unwrap_err().to_string(),
        "blank harness slug \"\""
    );
    // A fixed bot's slug is deployment configuration and is not read.
    assert_eq!(
        AgentKind::for_session(CODEX_BOT_ID, ""),
        Ok(AgentKind::CodexCloud)
    );
}

/// A sandbox holds the session token and no provider key: opencode's one
/// provider is pointed at the egress's Anthropic gateway with the token as
/// its API key, whatever image the sandbox was built from.
#[test]
fn the_sandbox_reaches_anthropic_only_through_the_egress_gateway() {
    let egress = SandboxEgress {
        base_url: "https://egress.example.test/agent-harness-egress/".to_owned(),
        session_token: "placeholder-session-credential".to_owned(),
        mcp_servers: Vec::new(),
        custom_servers: Vec::new(),
    };
    let env: std::collections::BTreeMap<String, String> =
        egress.environment().into_iter().collect();

    assert_eq!(
        env[ANTHROPIC_API_KEY_VARIABLE],
        "placeholder-session-credential"
    );
    let opencode: serde_json::Value = serde_json::from_str(&env[OPENCODE_CONFIG_VARIABLE]).unwrap();
    assert_eq!(
        opencode,
        serde_json::json!({"provider": {"anthropic": {"options": {
            "baseURL": "https://egress.example.test/agent-harness-egress/anthropic/v1",
        }}}})
    );
    assert_eq!(
        env.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            ANTHROPIC_API_KEY_VARIABLE,
            EGRESS_URL_VARIABLE,
            SESSION_TOKEN_VARIABLE,
            OPENCODE_CONFIG_VARIABLE,
        ]
    );
}

#[test]
fn an_adopted_conversation_choice_follows_the_operators_current_limit() {
    let adopted = |auto_accept_permissions| PermissionPolicyConfig::Persona {
        kind: AgentKind::External,
        harness_allows_bypass: Some(false),
        auto_accept_permissions,
    };
    let now = |harness_allows_bypass| PermissionPolicyConfig::Persona {
        kind: AgentKind::External,
        harness_allows_bypass,
        auto_accept_permissions: Some(false),
    };
    // Pinned while the machine required prompts; the machine allows bypass now.
    assert_eq!(
        adopted(None).resolve_adopted(now(Some(true))),
        PermissionPolicy::AutoAccept
    );
    assert_eq!(
        adopted(Some(true)).resolve_adopted(now(Some(true))),
        PermissionPolicy::AutoAccept
    );
    assert_eq!(
        adopted(Some(false)).resolve_adopted(now(Some(true))),
        PermissionPolicy::Prompt
    );
    // Withdrawn bypass always asks, whatever was adopted.
    let allowed_then = PermissionPolicyConfig::Persona {
        kind: AgentKind::External,
        harness_allows_bypass: Some(true),
        auto_accept_permissions: Some(true),
    };
    assert_eq!(
        allowed_then.resolve_adopted(now(Some(false))),
        PermissionPolicy::Prompt
    );
    // A built-in runtime keeps its own policy.
    assert_eq!(
        PermissionPolicyConfig::Fixed(AgentKind::InMemory).resolve_adopted(now(None)),
        PermissionPolicy::AutoAccept
    );
}
