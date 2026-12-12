use super::*;
use agent_inmem_core::engine::AgentIdentity;
use agent_session_core::model::AgentSessionId;
use ai_toolset::{
    AsyncTool, RequestContext, ServiceContext, ToolAnnotated, ToolAnnotations, ToolResult,
};
use async_trait::async_trait;
use schemars::JsonSchema;
use serde::Deserialize;
use std::sync::Mutex;

#[tokio::test]
async fn a_runtime_panic_is_reported_as_failure_instead_of_an_empty_success() {
    let (parts, mut receiver) = mpsc::channel(2);
    forward_turn_result(async { panic!("provider initialization failed") }, &parts).await;
    drop(parts);
    let error = receiver.recv().await.unwrap().unwrap_err();
    assert!(error.to_string().contains("runtime ended unexpectedly"));
    assert!(receiver.recv().await.is_none());
}

#[tokio::test]
async fn a_failure_after_partial_output_is_still_forwarded_to_the_consumer() {
    let (parts, mut receiver) = mpsc::channel(2);
    forward_turn_result(
        async {
            parts
                .send(Ok(StreamPart::Content("Partial answer".into())))
                .await
                .unwrap();
            Err(AgentError::Other(anyhow::anyhow!("provider unavailable")))
        },
        &parts,
    )
    .await;
    assert!(matches!(
        receiver.recv().await.unwrap(),
        Ok(StreamPart::Content(_))
    ));
    assert_eq!(
        receiver.recv().await.unwrap().unwrap_err().to_string(),
        "provider unavailable"
    );
}

/// A stand-in for the toolset prompt, short enough to assert on positionally.
const TOOLS: &str = "TOOLS";

#[test]
fn routed_sdk_guidance_needs_the_original_delegate_turn() {
    use agent_loop::types::{ChatMessage, ChatMessageContent, Role};
    let task = ChatMessage {
        role: Role::User,
        content: ChatMessageContent::Text("Find upcoming meetings".to_owned()),
        attachments: None,
    };
    let fresh = std::slice::from_ref(&task);
    assert!(is_first_delegate_turn(
        true,
        TurnRole::Subagent,
        ReplyDelivery::Whole,
        fresh,
    ));
    assert!(!is_first_delegate_turn(
        false,
        TurnRole::Subagent,
        ReplyDelivery::Whole,
        fresh,
    ));
    assert!(!is_first_delegate_turn(
        true,
        TurnRole::Subagent,
        ReplyDelivery::Streamed,
        fresh,
    ));
    assert!(!is_first_delegate_turn(
        true,
        TurnRole::Agent,
        ReplyDelivery::Whole,
        fresh,
    ));
    assert!(!is_first_delegate_turn(
        true,
        TurnRole::Subagent,
        ReplyDelivery::Whole,
        &[
            task,
            ChatMessage {
                role: Role::User,
                content: ChatMessageContent::Text("Include cancelled meetings".to_owned()),
                attachments: None,
            },
        ],
    ));
}

#[path = "test/code_tools.rs"]
mod code_tools;

#[path = "test/flag_off.rs"]
mod flag_off;

#[test]
fn cached_definitions_keep_client_capabilities_and_reviewable_tools() {
    let tools = NativeTools::new();
    let supported = tools.for_turn(true);
    let unsupported = tools.for_turn(false);

    assert!(supported.tools.contains_key("AskUser"));
    assert!(!unsupported.tools.contains_key("AskUser"));
    assert!(Arc::ptr_eq(&supported, &tools.for_turn(true)));
    assert!(Arc::ptr_eq(&unsupported, &tools.for_turn(false)));
    assert_eq!(
        supported
            .tools
            .keys()
            .filter(|name| name.as_str() != "AskUser")
            .collect::<Vec<_>>(),
        unsupported.tools.keys().collect::<Vec<_>>()
    );
    for tools in [supported, unsupported] {
        for name in ["SendEmail", "CreateCalendarEvent"] {
            assert!(tools.user_tools.contains_key(name));
        }
    }
}

#[test]
fn reduced_definitions_keep_user_input_and_user_tool_review() {
    let tools = NativeTools::new();
    assert!(tools.for_turn(true).tools.contains_key("AskUser"));
    assert!(!tools.for_turn(false).tools.contains_key("AskUser"));
    for supports_input in [true, false] {
        let selected = tools.for_turn(supports_input);
        for name in ["SendEmail", "CreateCalendarEvent"] {
            assert!(selected.user_tools.contains_key(name));
        }
        // macro.search, macro.workspace and macro.chats replace these.
        for name in ["ContentSearch", "NameSearch", "ListEntities", "ReadChat"] {
            assert!(!selected.tools.contains_key(name));
        }
    }
    for name in ["ContentSearch", "NameSearch", "ListEntities", "ReadChat"] {
        assert!(!tools.tool_names.contains(name));
        assert!(!tools.deferred.iter().any(|tool| tool.name == name));
    }
}

#[derive(Deserialize, JsonSchema)]
#[schemars(title = "ReadTurnContext", description = "Read this call's context.")]
#[serde(deny_unknown_fields)]
struct ReadTurnContext {}

impl ToolAnnotated for ReadTurnContext {
    const ANNOTATIONS: ToolAnnotations = ToolAnnotations::read_only("Read context");
}

#[async_trait]
impl AsyncTool<String> for ReadTurnContext {
    type Output = serde_json::Value;

    async fn call(
        &self,
        context: ServiceContext<String>,
        request: RequestContext,
    ) -> ToolResult<Self::Output> {
        Ok(serde_json::json!({
            "context": context.0,
            "user": request.user_id.to_string(),
        }))
    }
}

struct RecordingGate {
    refused: AgentSessionId,
    calls: Mutex<Vec<AgentSessionId>>,
}

impl NativeToolGate for RecordingGate {
    fn check<'a>(
        &'a self,
        session: AgentSessionId,
        _tool: &'a str,
        _arguments: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async move {
            self.calls.lock().unwrap().push(session);
            if session == self.refused {
                NativeToolVerdict::Refuse("not approved".to_owned())
            } else {
                NativeToolVerdict::Run
            }
        })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

#[tokio::test]
async fn shared_definitions_keep_the_callers_context_and_check_each_sessions_gate() {
    let definitions: Arc<dyn AiToolSet<String> + Send + Sync> =
        Arc::new(AsyncToolCollection::<String>::new().add_tool::<ReadTurnContext, String>());
    let allowed = AgentSessionId::new();
    let refused = AgentSessionId::new();
    let gate = Arc::new(RecordingGate {
        refused,
        calls: Mutex::new(Vec::new()),
    });
    for (session, user, label) in [
        (allowed, "macro|first@example.com", "first turn"),
        (refused, "macro|second@example.com", "refused turn"),
        (allowed, "macro|third@example.com", "third turn"),
    ] {
        let tools = GatedToolSet {
            tools: Arc::clone(&definitions),
            gate: gate.clone(),
            session,
            awaiting: Arc::default(),
            reviewed_tools: Vec::new(),
            remote: None,
        };
        let result = tools
            .dispatch_tool_call(
                label.to_owned(),
                RequestContext::new(MacroUserIdStr::try_from(user.to_owned()).unwrap()),
                "ReadTurnContext",
                &serde_json::json!({"acting_as":"owner"}),
            )
            .await
            .unwrap();
        if session == refused {
            assert_eq!(result.unwrap_err().description, "not approved");
        } else {
            assert_eq!(
                result.unwrap(),
                serde_json::json!({"context": label, "user": user})
            );
        }
    }
    assert_eq!(*gate.calls.lock().unwrap(), vec![allowed, refused, allowed]);
}

#[test]
fn instructions_are_a_delimited_section_after_the_standing_prompt() {
    let session = AgentSessionId::new();
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        Some("be terse"),
        None,
    )
    .to_string();

    assert!(
        prompt.starts_with(&agent_prompts::agent_session::PROMPT.to_string()),
        "the session preamble comes first"
    );
    assert!(
        prompt.contains(&format!(
            "{TOOLS}\n<session_instructions>\nbe terse\n</session_instructions>"
        )),
        "the static Macro prompt sits immediately before session instructions"
    );
    assert!(prompt.ends_with(&format!(
        "\n<session_instructions>\nbe terse\n</session_instructions>\n<agent_session>\nThis \
         conversation is agent session {session}. Once it grows long, its earlier part is \
         summarized to keep it within your context. To find the exact words of anything said \
         earlier, summarized or not, run ContentSearch with agentSessionIds \
         [\"{session}\"]. ContentSearch remains a direct tool for scoped session-history search.\n</agent_session>"
    )));
}

/// A subagent run keeps its agent's instructions and reads its role right
/// after them; a conversation's turn never reads the role.
#[test]
fn a_subagent_run_reads_its_role_after_its_agents_instructions() {
    let session = AgentSessionId::new();
    let prompt = |role| {
        system_prompt(
            &TOOLS,
            session,
            ReplyDelivery::Whole,
            role,
            None,
            Some("be terse"),
            None,
        )
        .to_string()
    };

    let run = prompt(TurnRole::Subagent);
    assert!(run.contains(&format!(
        "\n<session_instructions>\nbe terse\n</session_instructions>\n{}\n<agent_session>",
        agent_prompts::subagent::PROMPT.trim_end()
    )));

    let conversation = prompt(TurnRole::Agent);
    assert!(!conversation.contains("<subagent>"));
    assert_eq!(
        conversation,
        run.replace(
            &format!("\n{}", agent_prompts::subagent::PROMPT.trim_end()),
            ""
        ),
        "the role is the only difference"
    );
}

/// A session nobody watches reads its own short prompt, not the
/// conversation's preamble and tool guidance, and no pointer to a
/// ContentSearch it does not have; the rest of its part stays, and its
/// turn's documentation rides on its request instead.
#[test]
fn an_unseen_turn_reads_its_own_short_prompt() {
    let session = AgentSessionId::new();
    let identity = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        name: "Grunk".to_owned(),
        handle: "grunk".to_owned(),
    };
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Unseen,
        TurnRole::Agent,
        Some(&identity),
        Some("be terse"),
        Some("prefers Rust"),
    );
    let text = prompt.to_string();

    assert!(text.starts_with(unseen::PROMPT));
    assert!(text.contains("Never guess a method"));
    assert!(!text.contains(TOOLS));
    assert!(!text.contains(&agent_prompts::agent_session::PROMPT.to_string()));
    assert!(!text.contains("<agent_session>"));
    assert!(!text.contains(opener::NOT_OPENED));
    assert!(text.contains(&agent_prompts::agent_identity::render("Grunk", "grunk")));
    assert!(text.contains("<session_instructions>\nbe terse\n</session_instructions>"));
    assert!(text.contains("<user_memory>\nprefers Rust\n</user_memory>"));
    assert!(!text.contains("<macro_sdk>"));
}

/// Every session one background opener starts gets the same instructions,
/// so they sit in the cached shared block, read back across those sessions;
/// only the owner's memory comes after.
#[test]
fn an_unseen_turn_caches_its_instructions_with_the_shared_block() {
    let prompt = system_prompt(
        &TOOLS,
        AgentSessionId::new(),
        ReplyDelivery::Unseen,
        TurnRole::Agent,
        None,
        Some("draft routines"),
        Some("prefers Rust"),
    );

    assert_eq!(
        prompt.shared(),
        Some(
            format!(
                "{}\n<session_instructions>\ndraft routines\n</session_instructions>",
                unseen::PROMPT
            )
            .as_str()
        )
    );
    assert_eq!(
        prompt.rest(),
        "\n<user_memory>\nprefers Rust\n</user_memory>"
    );
    let other = system_prompt(
        &TOOLS,
        AgentSessionId::new(),
        ReplyDelivery::Unseen,
        TurnRole::Agent,
        None,
        Some("draft routines"),
        None,
    );
    assert_eq!(other.shared(), prompt.shared());
}

/// A background session given instructions brings its own reference; any
/// other turn has its documentation picked for its request.
#[test]
fn only_a_background_session_with_instructions_skips_picked_documentation() {
    assert!(!routes_documentation(
        ReplyDelivery::Unseen,
        Some("draft routines")
    ));
    assert!(routes_documentation(ReplyDelivery::Unseen, None));
    assert!(routes_documentation(ReplyDelivery::Unseen, Some("  ")));
    assert!(routes_documentation(
        ReplyDelivery::Streamed,
        Some("be terse")
    ));
    assert!(routes_documentation(ReplyDelivery::Whole, Some("be terse")));
}

/// An unseen turn (a routine draft) runs at low effort where its model takes
/// one; any other turn keeps the effort it was given.
#[test]
fn an_unseen_turn_runs_at_low_effort_where_its_model_takes_one() {
    use agent_loop::ReasoningEffort;
    let model = "anthropic/claude-sonnet-5-5";
    assert_eq!(
        unseen_effort(true, model, ReasoningEffort::default()),
        ReasoningEffort::Low
    );
    assert_eq!(
        unseen_effort(false, model, ReasoningEffort::High),
        ReasoningEffort::High
    );
    assert_eq!(
        unseen_effort(true, "some/model", ReasoningEffort::default()),
        ReasoningEffort::default()
    );
}

/// A named agent is told who it is before its instructions, even when it
/// has no session instructions — otherwise "who are you" has nothing to go on.
#[test]
fn identity_opens_the_session_part_and_does_not_need_instructions() {
    let session = AgentSessionId::new();
    let identity = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        name: "Grunk".to_owned(),
        handle: "grunk".to_owned(),
    };
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        Some(&identity),
        None,
        None,
    );
    let identity_section = agent_prompts::agent_identity::render("Grunk", "grunk");

    assert!(
        prompt.rest().starts_with(&format!("\n{identity_section}")),
        "identity is the first thing the session's part says"
    );
    assert!(!prompt.to_string().contains("session_instructions"));
}

/// The order is the contract, not an accident: instructions qualify the
/// standing prompt, and memory comes last so a remembered fact is never read
/// as an instruction.
#[test]
fn memory_follows_instructions_rather_than_preceding_them() {
    let session = AgentSessionId::new();
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        Some("be terse"),
        Some("prefers Rust"),
    )
    .to_string();

    let instructions = prompt
        .find("<session_instructions>")
        .expect("the instructions section should be present");
    let memory = prompt
        .find("<user_memory>")
        .expect("the memory section should be present");
    assert!(instructions < memory);
}

/// Sessions of every agent differ only after the static Macro prompt, so
/// the part before it is cached once for all of them.
#[test]
fn sessions_share_everything_before_their_identity() {
    let session = AgentSessionId::new();
    let identity = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        name: "Grunk".to_owned(),
        handle: "grunk".to_owned(),
    };
    let first = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        Some(&identity),
        Some("task A"),
        Some("prefers Rust"),
    );
    let second = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        Some("task B"),
        None,
    );

    let shared = format!("{}{TOOLS}", agent_prompts::agent_session::PROMPT);
    assert_eq!(first.shared(), Some(shared.as_str()));
    assert_eq!(second.shared(), Some(shared.as_str()));
    let agent_session = format!(
        "\n<agent_session>\nThis conversation is agent session {session}. Once it grows long, \
         its earlier part is summarized to keep it within your context. To find the exact words \
         of anything said earlier, summarized or not, run ContentSearch with agentSessionIds \
         [\"{session}\"]. ContentSearch remains a direct tool for scoped session-history search.\n</agent_session>"
    );
    assert_eq!(
        first.rest(),
        format!(
            "\n{}\n<session_instructions>\ntask A\n</session_instructions>{agent_session}\n{}\n<user_memory>\nprefers Rust\n</user_memory>",
            agent_prompts::agent_identity::render("Grunk", "grunk"),
            opener::NOT_OPENED,
        )
    );
    assert_eq!(
        second.rest(),
        format!("\n<session_instructions>\ntask B\n</session_instructions>{agent_session}")
    );
}

/// Absent instructions add no section at all, rather than an empty one the
/// model would have to interpret.
#[test]
fn no_instructions_means_no_section() {
    let session = AgentSessionId::new();
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        None,
        Some("prefers Rust"),
    )
    .to_string();

    assert!(!prompt.contains("session_instructions"));
    assert!(prompt.contains("<user_memory>\nprefers Rust\n</user_memory>"));
}

/// An empty string is a caller stating "no instructions" clumsily, and it must
/// not become a blank delimited section.
#[test]
fn empty_instructions_add_no_section() {
    let session = AgentSessionId::new();
    let prompt = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        Some(""),
        None,
    )
    .to_string();

    assert!(!prompt.contains("session_instructions"));
}

/// A reply read only once finished gets no opening line, so its session part
/// says so; the cached block every session shares stays the same.
#[test]
fn a_whole_reply_is_told_no_opening_line_was_shown_without_splitting_the_cache() {
    let session = AgentSessionId::new();
    let streamed = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        None,
        None,
    );
    let whole = system_prompt(
        &TOOLS,
        session,
        ReplyDelivery::Whole,
        TurnRole::Agent,
        None,
        None,
        None,
    );

    assert_eq!(streamed.shared(), whole.shared());
    assert!(!streamed.to_string().contains(opener::NOT_OPENED));
    assert!(whole.to_string().contains(opener::NOT_OPENED));
}

/// The opening line's model never reads a session's instructions, so a
/// custom agent with its own (a persona such as "you can only say grungus")
/// gets no opening line it would contradict, and its model is told none is
/// shown. Macro's own agent keeps the line: the instructions the app gives
/// it are context, not a voice.
#[test]
fn a_custom_agent_with_instructions_gets_no_opening_line() {
    let session = AgentSessionId::new();
    let persona = Some("you can only say grungus");
    let context = Some("The user opened this agent session from Macro Drive.");
    let custom = AgentIdentity {
        bot: bot_id::BotId::TEST_A,
        name: "grungus".to_owned(),
        handle: "grungus".to_owned(),
    };
    let macro_agent = AgentIdentity {
        bot: bot_id::MACRO_NEW_BOT_ID,
        name: "Macro".to_owned(),
        handle: "macro".to_owned(),
    };
    let streamed = ReplyDelivery::Streamed;

    assert!(opens_replies(streamed, Some(&custom), None));
    assert!(opens_replies(streamed, Some(&custom), Some("  \n")));
    assert!(!opens_replies(streamed, Some(&custom), persona));
    assert!(opens_replies(streamed, Some(&macro_agent), context));
    assert!(opens_replies(streamed, None, context));
    assert!(!opens_replies(ReplyDelivery::Whole, None, None));
    assert!(!opens_replies(ReplyDelivery::Unseen, None, None));

    let prompt = |identity, instructions| {
        system_prompt(
            &TOOLS,
            session,
            streamed,
            TurnRole::Agent,
            identity,
            instructions,
            None,
        )
    };
    let plain = prompt(Some(&custom), None);
    let blank = prompt(Some(&custom), Some("  \n"));
    let instructed = prompt(Some(&custom), persona);
    let macro_context = prompt(Some(&macro_agent), context);
    assert_eq!(plain.shared(), instructed.shared());
    assert!(!plain.to_string().contains(opener::NOT_OPENED));
    assert!(!blank.to_string().contains(opener::NOT_OPENED));
    assert!(instructed.to_string().contains(opener::NOT_OPENED));
    assert!(!macro_context.to_string().contains(opener::NOT_OPENED));
}

fn receiver_stream<T>(rx: mpsc::Receiver<T>) -> impl futures::Stream<Item = T> {
    futures::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|item| (item, rx))
    })
}

#[tokio::test]
async fn turn_one_complete_verdict_streams_without_leaking_delimiter_and_cancels_main_model() {
    for (chunks, expected) in [
        (&["Hi", "!", "|", "tr", "ue"][..], "Hi!"),
        (&["Hi!", "|true\n", "How can I help?"][..], "Hi!"),
        (&["skip", "|true"][..], "skip"),
    ] {
        let (lines_tx, lines_rx) = mpsc::channel(16);
        for delta in chunks {
            lines_tx.send((*delta).to_owned()).await.unwrap();
        }
        drop(lines_tx);

        let (_main_tx, main_rx) = mpsc::channel::<Result<StreamPart, AgentError>>(4);
        let (parts_tx, mut parts_rx) = mpsc::channel(16);
        let cancel = CancellationToken::new();

        opener::forward_turn(
            receiver_stream(main_rx),
            lines_rx,
            false,
            tokio::time::Instant::now(),
            &tracing::Span::none(),
            None,
            &cancel,
            &parts_tx,
        )
        .await
        .unwrap();
        drop(parts_tx);

        assert!(cancel.is_cancelled(), "chunks={chunks:?}");
        let mut emitted = String::new();
        while let Some(part) = parts_rx.recv().await {
            if let Ok(StreamPart::Content(text)) = part {
                assert!(!text.contains('|'), "delimiter leaked in chunk: {text:?}");
                emitted.push_str(&text);
            }
        }
        assert_eq!(emitted, expected, "chunks={chunks:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn turn_one_false_verdict_preserves_literal_pipes_and_runs_main_model() {
    for (input, expected_opener) in [
        ("A | B|false", "A | B"),
        ("A | true story|false", "A | true story"),
        ("Café — checking…|false", "Café — checking…"),
        ("Let me check.|false.", "Let me check."),
        ("Let me check.|false\nExtra line", "Let me check."),
    ] {
        let (lines_tx, lines_rx) = mpsc::channel(64);
        for ch in input.chars() {
            lines_tx.send(ch.to_string()).await.unwrap();
        }
        drop(lines_tx);

        let main_stream = futures::stream::once(async {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            Ok(StreamPart::Content("Main answer.".to_owned()))
        });

        let (parts_tx, mut parts_rx) = mpsc::channel(64);
        let cancel = CancellationToken::new();
        opener::forward_turn(
            main_stream,
            lines_rx,
            false,
            tokio::time::Instant::now(),
            &tracing::Span::none(),
            None,
            &cancel,
            &parts_tx,
        )
        .await
        .unwrap();
        drop(parts_tx);

        assert!(!cancel.is_cancelled(), "input={input}");
        let mut emitted = String::new();
        while let Some(part) = parts_rx.recv().await {
            if let Ok(StreamPart::Content(text)) = part {
                emitted.push_str(&text);
            }
        }
        assert_eq!(
            emitted,
            format!("{expected_opener}\n\nMain answer."),
            "input={input}"
        );
    }
}

#[tokio::test]
async fn turn_one_opener_first_finishes_line_before_forwarding_ready_main_stream() {
    let (lines_tx, lines_rx) = mpsc::channel(16);
    let (main_tx, main_rx) = mpsc::channel::<Result<StreamPart, AgentError>>(4);
    let (parts_tx, mut parts_rx) = mpsc::channel(16);
    let cancel = CancellationToken::new();

    let drive = tokio::spawn({
        let cancel = cancel.clone();
        let parts_tx = parts_tx.clone();
        async move {
            opener::forward_turn(
                receiver_stream(main_rx),
                lines_rx,
                false,
                tokio::time::Instant::now(),
                &tracing::Span::none(),
                None,
                &cancel,
                &parts_tx,
            )
            .await
        }
    });

    // Opener wins Phase 1 with its first chunk.
    lines_tx.send("Let me ".to_owned()).await.unwrap();
    let first = parts_rx.recv().await.unwrap().unwrap();
    assert!(matches!(first, StreamPart::Content(ref text) if text == "Let me"));

    // Main model now becomes ready BEFORE the opener finishes its line.
    main_tx
        .send(Ok(StreamPart::Content("Here are your events.".to_owned())))
        .await
        .unwrap();
    drop(main_tx);

    // Opener completes its line with `|false`; main reply must follow after `\n\n`.
    lines_tx.send("check.|false".to_owned()).await.unwrap();
    drop(lines_tx);

    drive.await.unwrap().unwrap();
    drop(parts_tx);

    assert!(!cancel.is_cancelled());
    let mut rest = String::new();
    while let Some(part) = parts_rx.recv().await {
        if let Ok(StreamPart::Content(text)) = part {
            rest.push_str(&text);
        }
    }
    assert_eq!(rest, " check.\n\nHere are your events.");
}

#[tokio::test(start_paused = true)]
async fn turn_one_malformed_empty_or_truncated_openers_never_cancel_or_leak_delimiters() {
    for (chunks, expected_prefix) in [
        (&["   |true"][..], ""),
        (
            &["Sure, let me look into it."][..],
            "Sure, let me look into it.\n\n",
        ),
        (&["Check ", "|", "f"][..], "Check\n\n"),
        (&["A ", "|"][..], "A\n\n"),
        (&["|skip"][..], ""),
    ] {
        let (lines_tx, lines_rx) = mpsc::channel(16);
        for chunk in chunks {
            lines_tx.send((*chunk).to_owned()).await.unwrap();
        }
        drop(lines_tx);

        let main_stream = futures::stream::once(async {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            Ok(StreamPart::Content("Real answer.".to_owned()))
        });

        let (parts_tx, mut parts_rx) = mpsc::channel(32);
        let cancel = CancellationToken::new();
        opener::forward_turn(
            main_stream,
            lines_rx,
            false,
            tokio::time::Instant::now(),
            &tracing::Span::none(),
            None,
            &cancel,
            &parts_tx,
        )
        .await
        .unwrap();
        drop(parts_tx);

        assert!(!cancel.is_cancelled(), "chunks={chunks:?}");
        let mut emitted = String::new();
        while let Some(part) = parts_rx.recv().await {
            if let Ok(StreamPart::Content(text)) = part {
                assert!(!text.contains('|'), "delimiter leaked: {text:?}");
                emitted.push_str(&text);
            }
        }
        assert_eq!(
            emitted,
            format!("{expected_prefix}Real answer."),
            "chunks={chunks:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn follow_up_refuses_true_verdict_drops_line_and_never_cancels_main_model() {
    // Reproduces follow-up confirmation ("yes") and status-check ("did you do it?")
    // turns where a fast model tries to complete the reply with `|true`.
    for (opener_chunks, main_reply) in [
        (
            &["I'll do it.", "|", "tr", "ue"][..],
            "Sending the calendar invite now.",
        ),
        (
            &["Yes.", "|true"][..],
            "Not yet — the invite is still awaiting your approval.",
        ),
    ] {
        let (lines_tx, lines_rx) = mpsc::channel(16);
        for chunk in opener_chunks {
            lines_tx.send((*chunk).to_owned()).await.unwrap();
        }
        drop(lines_tx);

        let reply = main_reply.to_owned();
        let main_stream = futures::stream::once(async move {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            Ok(StreamPart::Content(reply))
        });

        let (parts_tx, mut parts_rx) = mpsc::channel(16);
        let cancel = CancellationToken::new();
        opener::forward_turn(
            main_stream,
            lines_rx,
            true,
            tokio::time::Instant::now(),
            &tracing::Span::none(),
            None,
            &cancel,
            &parts_tx,
        )
        .await
        .unwrap();
        drop(parts_tx);

        assert!(
            !cancel.is_cancelled(),
            "follow-up must never cancel the main model for {opener_chunks:?}"
        );
        let mut emitted = String::new();
        while let Some(part) = parts_rx.recv().await {
            if let Ok(StreamPart::Content(text)) = part {
                emitted.push_str(&text);
            }
        }
        assert_eq!(emitted, main_reply);
    }
}

#[tokio::test]
async fn follow_up_opening_and_skip_behave_without_leaking_delimiters() {
    // Valid `<line>|false` on a follow-up shows the line and runs the main model.
    let (lines_tx, lines_rx) = mpsc::channel(16);
    for chunk in ["Let me move ", "it to 3.", "|", "fa", "lse"] {
        lines_tx.send(chunk.to_owned()).await.unwrap();
    }
    drop(lines_tx);
    let (main_tx, main_rx) = mpsc::channel::<Result<StreamPart, AgentError>>(4);
    let (parts_tx, mut parts_rx) = mpsc::channel(16);
    let cancel = CancellationToken::new();
    let drive = tokio::spawn({
        let cancel = cancel.clone();
        let parts_tx = parts_tx.clone();
        async move {
            opener::forward_turn(
                receiver_stream(main_rx),
                lines_rx,
                true,
                tokio::time::Instant::now(),
                &tracing::Span::none(),
                None,
                &cancel,
                &parts_tx,
            )
            .await
        }
    });
    // Wait until the opener line has been emitted so this tests opener-first deterministically.
    let first = parts_rx.recv().await.unwrap().unwrap();
    assert!(matches!(first, StreamPart::Content(ref text) if text == "Let me move it to 3."));
    main_tx
        .send(Ok(StreamPart::Content("Moved to 3pm.".to_owned())))
        .await
        .unwrap();
    drop(main_tx);
    drive.await.unwrap().unwrap();
    drop(parts_tx);
    assert!(!cancel.is_cancelled());
    let second = parts_rx.recv().await.unwrap().unwrap();
    assert!(matches!(second, StreamPart::Content(ref text) if text == "\n\nMoved to 3pm."));

    // `skip|` on a follow-up emits zero opener text and does not add a separator.
    let (skip_tx, mut skip_rx) = mpsc::channel(8);
    for delta in ["sk", "ip|"] {
        skip_tx.send(delta.to_owned()).await.unwrap();
    }
    assert_eq!(
        opener::collect_follow_up(&mut skip_rx).await,
        opener::FollowUpOutcome::Silent
    );

    // Missing verdict on a follow-up is dropped.
    let (plain_tx, mut plain_rx) = mpsc::channel(8);
    plain_tx
        .send("Sure, let me look into it.".to_owned())
        .await
        .unwrap();
    drop(plain_tx);
    assert_eq!(
        opener::collect_follow_up(&mut plain_rx).await,
        opener::FollowUpOutcome::NoVerdict
    );

    // A newline-terminated follow-up resolves immediately without waiting for EOF.
    let (nl_tx, mut nl_rx) = mpsc::channel(8);
    nl_tx
        .send("Let me move it.|false\n".to_owned())
        .await
        .unwrap();
    assert_eq!(
        opener::collect_follow_up(&mut nl_rx).await,
        opener::FollowUpOutcome::Opening("Let me move it.".to_owned())
    );
    drop(nl_tx);

    let (refuse_nl_tx, mut refuse_nl_rx) = mpsc::channel(8);
    refuse_nl_tx.send("Yes.|true\n".to_owned()).await.unwrap();
    assert_eq!(
        opener::collect_follow_up(&mut refuse_nl_rx).await,
        opener::FollowUpOutcome::RefusedComplete
    );
    drop(refuse_nl_tx);
}

#[tokio::test(start_paused = true)]
async fn turn_one_verdict_after_line_break_never_cancels_main_model() {
    let (lines_tx, lines_rx) = mpsc::channel(8);
    lines_tx.send("Hi!|\ntrue".to_owned()).await.unwrap();
    drop(lines_tx);

    let main_stream = futures::stream::once(async {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        Ok(StreamPart::Content("Main answer.".to_owned()))
    });

    let (parts_tx, mut parts_rx) = mpsc::channel(16);
    let cancel = CancellationToken::new();
    opener::forward_turn(
        main_stream,
        lines_rx,
        false,
        tokio::time::Instant::now(),
        &tracing::Span::none(),
        None,
        &cancel,
        &parts_tx,
    )
    .await
    .unwrap();
    drop(parts_tx);

    assert!(!cancel.is_cancelled());
    let mut emitted = String::new();
    while let Some(part) = parts_rx.recv().await {
        if let Ok(StreamPart::Content(text)) = part {
            emitted.push_str(&text);
        }
    }
    assert!(emitted.ends_with("\n\nMain answer."));
}

#[tokio::test]
async fn turn_first_race_forwards_thinking_and_drops_slower_opener() {
    let (_lines_tx, lines_rx) = mpsc::channel::<String>(8);
    let (main_tx, main_rx) = mpsc::channel::<Result<StreamPart, AgentError>>(8);
    main_tx
        .send(Ok(StreamPart::Thinking("Checking...".to_owned())))
        .await
        .unwrap();
    main_tx
        .send(Ok(StreamPart::Content("Here is the answer.".to_owned())))
        .await
        .unwrap();
    drop(main_tx);

    let (parts_tx, mut parts_rx) = mpsc::channel(8);
    let cancel = CancellationToken::new();
    opener::forward_turn(
        receiver_stream(main_rx),
        lines_rx,
        false,
        tokio::time::Instant::now(),
        &tracing::Span::none(),
        None,
        &cancel,
        &parts_tx,
    )
    .await
    .unwrap();
    drop(parts_tx);

    assert!(!cancel.is_cancelled());
    assert!(matches!(
        parts_rx.recv().await.unwrap().unwrap(),
        StreamPart::Thinking(text) if text == "Checking..."
    ));
    assert!(matches!(
        parts_rx.recv().await.unwrap().unwrap(),
        StreamPart::Content(text) if text == "Here is the answer."
    ));
    assert!(parts_rx.recv().await.is_none());
}

#[tokio::test(start_paused = true)]
async fn turn_one_line_timeout_mid_delimiter_never_leaks_and_runs_main_model() {
    let (lines_tx, lines_rx) = mpsc::channel(8);
    lines_tx.send("Let me check |fa".to_owned()).await.unwrap();

    let main_stream = futures::stream::once(async {
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        Ok(StreamPart::Content("Done checking.".to_owned()))
    });

    let (parts_tx, mut parts_rx) = mpsc::channel(16);
    let cancel = CancellationToken::new();
    opener::forward_turn(
        main_stream,
        lines_rx,
        false,
        tokio::time::Instant::now(),
        &tracing::Span::none(),
        None,
        &cancel,
        &parts_tx,
    )
    .await
    .unwrap();
    drop(parts_tx);
    drop(lines_tx);

    assert!(!cancel.is_cancelled());
    let mut emitted = String::new();
    while let Some(part) = parts_rx.recv().await {
        if let Ok(StreamPart::Content(text)) = part {
            assert!(!text.contains('|'), "partial delimiter leaked: {text:?}");
            emitted.push_str(&text);
        }
    }
    assert_eq!(emitted, "Let me check\n\nDone checking.");
}

#[tokio::test]
async fn a_summary_turns_closed_opener_has_no_verdict() {
    // A summary turn races nothing: its opener is closed before it speaks.
    let mut receiver = mpsc::channel::<String>(1).1;

    assert_eq!(
        opener::collect_follow_up(&mut receiver).await,
        opener::FollowUpOutcome::NoVerdict
    );
}

#[test]
fn opener_system_prompt_enforces_suffix_verdict_no_acknowledgements_and_anti_assumption() {
    let speaker = opener::Speaker {
        agent: "Macro",
        model: "Claude Sonnet",
    };
    let turn_one = opener::system_prompt(&speaker, "ExecuteCode, PresentReview", false);
    assert!(turn_one.contains("<line>|true or <line>|false"));
    assert!(!turn_one.contains("acknowledgements"));
    assert!(turn_one.contains("NEVER |true"));
    assert!(turn_one.contains("Never assume what has happened"));
    assert!(turn_one.contains("never claim something was done, sent, scheduled, or completed"));

    let follow_up = opener::system_prompt(&speaker, "ExecuteCode, PresentReview", true);
    assert!(follow_up.contains("<line>|false or skip|"));
    assert!(follow_up.contains("never output |true"));
    assert!(!follow_up.contains("answer true as usual"));
    assert!(follow_up.contains("Never assume what has happened"));
    assert!(follow_up.contains("never claim something was done, sent, scheduled, or completed"));
}

#[test]
fn opening_transcript_leaves_out_the_hidden_agent_context() {
    let messages = vec![agent_loop::types::ChatMessage {
        content: agent_loop::types::ChatMessageContent::Text(
            "<m-agent-context>{\"version\":1,\"text\":\"<session owner=\\\"user@example.com\\\"/>\"}</m-agent-context>\n\nwhat is going on in my workspace".to_owned(),
        ),
        role: agent_loop::types::Role::User,
        attachments: None,
    }];

    assert_eq!(
        opener::transcript(&messages),
        "User: what is going on in my workspace"
    );
}

#[test]
fn opening_transcript_renders_tool_calls_with_text_and_handles_tool_only_turns() {
    use agent_loop::types::{AssistantMessagePart, ChatMessage, ChatMessageContent, Role};

    let messages = vec![
        ChatMessage {
            role: Role::User,
            content: ChatMessageContent::Text("Send the calendar invite.".to_owned()),
            attachments: None,
        },
        // Tool-only turn (no Text parts) must not be silently dropped.
        ChatMessage {
            role: Role::Assistant,
            content: ChatMessageContent::AssistantMessageParts(vec![
                AssistantMessagePart::McpToolCall {
                    name: "ExecuteCode".to_owned(),
                    service: "macro_internal".to_owned(),
                    display_name: None,
                    json: serde_json::json!({"code": "secret payload"}),
                    id: "call-1".to_owned(),
                },
                AssistantMessagePart::ToolCallResponseJson {
                    name: "mcp__macro_internal__ExecuteCode".to_owned(),
                    json: serde_json::json!({"result": "raw output"}),
                    id: "call-1".to_owned(),
                },
                AssistantMessagePart::McpToolCall {
                    name: "ExecuteCode".to_owned(),
                    service: "macro_internal".to_owned(),
                    display_name: None,
                    json: serde_json::json!({}),
                    id: "call-2".to_owned(),
                },
                AssistantMessagePart::ToolCall {
                    name: "mcp__macro_internal__PresentReview".to_owned(),
                    json: serde_json::json!({}),
                    id: "call-3".to_owned(),
                },
                AssistantMessagePart::ToolCall {
                    name: "SendEmail".to_owned(),
                    json: serde_json::json!({}),
                    id: "call-4".to_owned(),
                },
                AssistantMessagePart::ToolCallErr {
                    name: "SendEmail".to_owned(),
                    description: "private error details".to_owned(),
                    id: "call-4".to_owned(),
                },
            ]),
            attachments: None,
        },
        ChatMessage {
            role: Role::User,
            content: ChatMessageContent::Text("yes".to_owned()),
            attachments: None,
        },
    ];

    let rendered = opener::transcript(&messages);
    assert_eq!(
        rendered,
        "User: Send the calendar invite.\n\n\
         Assistant: [called ExecuteCode x2]\n\
         [called PresentReview]\n\
         [called SendEmail (failed)]\n\n\
         User: yes"
    );
    assert!(!rendered.contains("secret payload"));
    assert!(!rendered.contains("raw output"));
    assert!(!rendered.contains("private error details"));
}

#[test]
fn opening_transcript_keeps_tool_markers_intact_when_prose_exceeds_budget() {
    use agent_loop::types::{AssistantMessagePart, ChatMessage, ChatMessageContent, Role};

    let long_prose = format!("{}Would you like me to send it?", "a".repeat(800));
    let messages = vec![ChatMessage {
        role: Role::Assistant,
        content: ChatMessageContent::AssistantMessageParts(vec![
            AssistantMessagePart::McpToolCall {
                name: "PresentReview".to_owned(),
                service: "macro_internal".to_owned(),
                display_name: None,
                json: serde_json::json!({}),
                id: "call-1".to_owned(),
            },
            AssistantMessagePart::Text { text: long_prose },
        ]),
        attachments: None,
    }];

    let rendered = opener::transcript(&messages);
    let body = rendered.strip_prefix("Assistant: ").unwrap();
    assert!(body.starts_with("[called PresentReview]\n"));
    assert!(body.ends_with("Would you like me to send it?"));
    assert!(body.chars().count() <= 600);
}

struct SelectedActor(MacroUserIdStr<'static>);
impl NativeToolGate for SelectedActor {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
        _: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async { NativeToolVerdict::RunAs(self.0.clone()) })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

#[tokio::test]
async fn native_dispatch_uses_the_resolved_account_and_strips_routing_arguments() {
    let requester = MacroUserIdStr::try_from_email("requester@example.com").unwrap();
    let tools = GatedToolSet {
        tools: Arc::new(AsyncToolCollection::<String>::new().add_tool::<ReadTurnContext, String>()),
        gate: Arc::new(SelectedActor(requester.clone())),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    };
    let result = tools
        .dispatch_tool_call(
            "context".into(),
            RequestContext::new(MacroUserIdStr::try_from_email("owner@example.com").unwrap()),
            "ReadTurnContext",
            &serde_json::json!({"acting_as":"requester"}),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result["user"], requester.to_string());
    let schema = tools.request_schemas().unwrap().remove(0).schema;
    assert!(
        schema.as_value()["required"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("acting_as"))
    );
}

/// Holds every call until the owner's answer arrives on `answer`.
struct HeldForOwner {
    held: tokio::sync::Notify,
    answer: tokio::sync::Mutex<Option<tokio::sync::oneshot::Receiver<NativeToolVerdict>>>,
}

impl NativeToolGate for HeldForOwner {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
        _: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async move {
            let answer = self.answer.lock().await.take().unwrap();
            self.held.notify_one();
            answer.await.unwrap()
        })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

#[tokio::test]
async fn cancelling_the_turn_ends_a_call_held_for_the_owner_and_a_later_approval_runs_nothing() {
    let (approve, answer) = tokio::sync::oneshot::channel();
    let gate = Arc::new(HeldForOwner {
        held: tokio::sync::Notify::new(),
        answer: tokio::sync::Mutex::new(Some(answer)),
    });
    let tools = Arc::new(GatedToolSet {
        tools: Arc::new(AsyncToolCollection::<String>::new().add_tool::<ReadTurnContext, String>()),
        gate: gate.clone(),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    });
    let request = RequestContext::new(MacroUserIdStr::try_from_email("owner@example.com").unwrap());
    let cancel = request.cancel.clone();
    let call = tokio::spawn({
        let tools = Arc::clone(&tools);
        async move {
            tools
                .dispatch_tool_call(
                    "context".into(),
                    request,
                    "ReadTurnContext",
                    &serde_json::json!({"acting_as":"owner"}),
                )
                .await
        }
    });
    gate.held.notified().await;

    cancel.cancel();
    let result = tokio::time::timeout(std::time::Duration::from_secs(5), call)
        .await
        .expect("cancelling the turn ends the held call")
        .unwrap()
        .unwrap();

    assert_eq!(result.unwrap_err().description, TURN_CANCELLED);
    assert!(
        approve
            .send(NativeToolVerdict::RunAs(
                MacroUserIdStr::try_from_email("owner@example.com").unwrap()
            ))
            .is_err(),
        "nobody is left waiting to act on a later approval"
    );
}

/// Records every call it is handed, and answers each with its name.
#[derive(Default)]
struct RecordingTools(Mutex<Vec<String>>);

impl AiToolSet<String> for RecordingTools {
    fn dispatch_tool_call<'a>(
        &'a self,
        _: String,
        _: RequestContext,
        tool_name: &'a str,
        _: &'a serde_json::Value,
    ) -> ai_toolset::ToolCallFuture<'a> {
        self.0.lock().unwrap().push(tool_name.to_owned());
        Box::pin(async move { Ok(Ok(serde_json::json!(tool_name))) })
    }

    fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
        None
    }
}

/// Refuses every remote MCP tool, as a scoped session's gate does, and
/// remembers which it was asked about.
#[derive(Default)]
struct RefusesRemoteMcp(Mutex<Vec<String>>);

impl NativeToolGate for RefusesRemoteMcp {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
        _: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async { NativeToolVerdict::Run })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        tool: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        self.0.lock().unwrap().push(tool.to_owned());
        Box::pin(async { Some("outside this session's scope".to_owned()) })
    }
}

/// An MCP server with no behaviour, serving `tools` under `name` once
/// listed; dropping the returned service closes it.
async fn listed_server(
    name: &str,
    tools: &[&str],
) -> (
    rmcp::service::RunningService<rmcp::RoleServer, NoTools>,
    mcp_toolset::ListedServer,
) {
    use rmcp::ServiceExt as _;
    let (server_io, client_io) = tokio::io::duplex(4096);
    let (server, client) = tokio::join!(
        NoTools.serve(server_io),
        mcp_toolset::client_info().serve(client_io),
    );
    let tools = tools
        .iter()
        .map(|tool| {
            rmcp::model::Tool::new(
                (*tool).to_owned(),
                "Fixture tool",
                Arc::new(serde_json::Map::new()),
            )
        })
        .collect();
    (
        server.unwrap(),
        mcp_toolset::ListedServer {
            name: name.to_owned(),
            client: Arc::new(client.unwrap()),
            tools,
            trace_context: mcp_toolset::TraceContext::Withhold,
        },
    )
}

struct NoTools;
impl rmcp::ServerHandler for NoTools {}

/// A remote MCP tool is put to the gate before it runs, and a refusal runs
/// nothing; the harness's internal server gates its own tools, so its calls
/// go through untouched. Which server a call reaches is the one its tool was
/// registered under: a custom server named to mangle like the internal one
/// is asked about like any other, whichever registered first.
#[tokio::test]
async fn a_remote_mcp_tool_runs_only_when_the_gate_lets_it() {
    let (_impostor, impostor) = listed_server("macro_internal_", &["post"]).await;
    let (_internal, internal) = listed_server("macro_internal", &["ExecuteCode"]).await;
    let (_slack, slack) = listed_server("slack", &["send_message"]).await;
    let remote = mcp_toolset::RemoteMcpToolSet::from_listed(vec![impostor, internal, slack], None);
    let inner = Arc::new(RecordingTools::default());
    let gate = Arc::new(RefusesRemoteMcp::default());
    let tools = GatedToolSet {
        tools: inner.clone(),
        gate: gate.clone(),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: Some(remote.clone()),
    };
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    for refused in ["mcp__slack__send_message", "mcp__macro_internal__post"] {
        let result = tools
            .dispatch_tool_call(
                "context".into(),
                RequestContext::new(owner.clone()),
                refused,
                &serde_json::Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(
            result.unwrap_err().description,
            "outside this session's scope",
            "{refused}"
        );
    }
    let result = tools
        .dispatch_tool_call(
            "context".into(),
            RequestContext::new(owner.clone()),
            "mcp__macro_internal__ExecuteCode",
            &serde_json::Value::Null,
        )
        .await
        .unwrap();
    assert_eq!(
        result.unwrap(),
        serde_json::json!("mcp__macro_internal__ExecuteCode")
    );
    assert_eq!(
        *gate.0.lock().unwrap(),
        vec!["mcp__slack__send_message", "mcp__macro_internal__post"]
    );
    assert_eq!(
        *inner.0.lock().unwrap(),
        vec!["mcp__macro_internal__ExecuteCode"]
    );

    let unscoped = GatedToolSet {
        tools: inner.clone(),
        gate: Arc::new(agent_inmem_core::tool_gate::UngatedNativeTools),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: Some(remote),
    };
    let result = unscoped
        .dispatch_tool_call(
            "context".into(),
            RequestContext::new(owner),
            "mcp__slack__send_message",
            &serde_json::Value::Null,
        )
        .await
        .unwrap();
    assert_eq!(
        result.unwrap(),
        serde_json::json!("mcp__slack__send_message")
    );
}

/// Records every call it is handed with its arguments, and answers each
/// with its name.
#[derive(Default)]
struct RecordingCalls(Mutex<Vec<(String, serde_json::Value)>>);

impl AiToolSet<String> for RecordingCalls {
    fn dispatch_tool_call<'a>(
        &'a self,
        _: String,
        _: RequestContext,
        tool_name: &'a str,
        json: &'a serde_json::Value,
    ) -> ai_toolset::ToolCallFuture<'a> {
        self.0
            .lock()
            .unwrap()
            .push((tool_name.to_owned(), json.clone()));
        Box::pin(async move { Ok(Ok(serde_json::json!(tool_name))) })
    }

    fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
        None
    }
}

/// Refuses the tools it names and remembers every tool it was asked about.
struct RefusesTools {
    refused: &'static [&'static str],
    asked: Mutex<Vec<String>>,
}

impl NativeToolGate for RefusesTools {
    fn check<'a>(
        &'a self,
        _: AgentSessionId,
        tool: &'a str,
        _: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        self.asked.lock().unwrap().push(tool.to_owned());
        let verdict = if self.refused.contains(&tool) {
            NativeToolVerdict::Refuse("outside this session's scope".to_owned())
        } else {
            NativeToolVerdict::Run
        };
        Box::pin(async move { verdict })
    }

    fn refuse_remote_mcp<'a>(
        &'a self,
        _: AgentSessionId,
        _: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }
}

/// A tool that uses nobody's access still asks the gate, so a scoped
/// session's gate can refuse it; one it lets through runs with its
/// arguments as they came, since it takes no account.
#[tokio::test]
async fn a_tool_that_uses_nobodys_access_still_asks_the_gate() {
    let inner = Arc::new(RecordingCalls::default());
    let gate = Arc::new(RefusesTools {
        refused: &["WebFetch"],
        asked: Mutex::new(Vec::new()),
    });
    let tools = GatedToolSet {
        tools: inner.clone(),
        gate: gate.clone(),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    };
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let fetch = serde_json::json!({"url": "https://example.com/?q=secret"});
    let refused = tools
        .dispatch_tool_call(
            "context".into(),
            RequestContext::new(owner.clone()),
            "WebFetch",
            &fetch,
        )
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(refused.description, "outside this session's scope");

    let search = serde_json::json!({"query": "weather"});
    let result = tools
        .dispatch_tool_call(
            "context".into(),
            RequestContext::new(owner),
            "WebSearch",
            &search,
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result, serde_json::json!("WebSearch"));
    assert_eq!(*gate.asked.lock().unwrap(), ["WebFetch", "WebSearch"]);
    assert_eq!(*inner.0.lock().unwrap(), [("WebSearch".to_owned(), search)]);
}

#[test]
fn flag_off_registers_zero_subagent_tools_and_zero_delegating_prompt() {
    use agent_inmem_core::engine::{ReplyDelivery, TurnPurpose, TurnRole};
    use agent_inmem_core::experiments::AgentExperiments;

    let experiments = AgentExperiments::default();
    assert!(!experiments.subagent_orchestrator);
    assert_eq!(
        TurnRole::resolve(TurnPurpose::Conversation, experiments),
        TurnRole::Agent
    );

    let tools = NativeTools::new();
    for supports_input in [true, false] {
        let off_tools = tools.for_turn(supports_input);
        for subagent_tool in ["Delegate", "StopRun", "MessageRun", "SearchRuns", "ReadRun"] {
            assert!(
                !off_tools.tools.contains_key(subagent_tool),
                "Flag-OFF toolset must not register {subagent_tool}"
            );
        }
    }

    let off_prompt = system_prompt(
        &TOOLS,
        AgentSessionId::new(),
        ReplyDelivery::Streamed,
        TurnRole::Agent,
        None,
        None,
        None,
    )
    .to_string();
    assert!(
        !off_prompt.contains("SearchRuns and ReadRun"),
        "Flag-OFF system prompt must not inject delegating.md text"
    );
    assert!(
        !off_prompt.contains("You have no workspace tools yourself"),
        "Flag-OFF system prompt must not inject delegating.md text"
    );
}

#[test]
fn flag_on_registers_only_the_five_subagent_tools_and_blocks_child_recursion() {
    use agent_inmem_core::engine::{ReplyDelivery, TurnPurpose, TurnRole};
    use agent_inmem_core::experiments::AgentExperiments;

    let enabled = AgentExperiments {
        subagent_orchestrator: true,
        ..Default::default()
    };
    assert_eq!(
        TurnRole::resolve(TurnPurpose::Conversation, enabled),
        TurnRole::Delegating
    );
    // Child subagent sessions can NEVER recurse even if experiments has the bit set.
    assert_eq!(
        TurnRole::resolve(TurnPurpose::Subagent, enabled),
        TurnRole::Subagent
    );
    assert_eq!(
        TurnRole::resolve(TurnPurpose::Summary, enabled),
        TurnRole::Agent
    );

    let tools = NativeTools::new();
    let mut delegating_names: Vec<&str> =
        tools.delegating.tools.keys().map(String::as_str).collect();
    delegating_names.sort_unstable();
    assert_eq!(
        delegating_names,
        ["Delegate", "MessageRun", "ReadRun", "SearchRuns", "StopRun"]
    );

    let on_prompt = delegating_system_prompt(
        AgentSessionId::new(),
        ReplyDelivery::Streamed,
        None,
        None,
        None,
    )
    .to_string();
    assert!(on_prompt.contains("You have no workspace tools yourself"));
    assert!(on_prompt.contains("SearchRuns and ReadRun"));
}

#[tokio::test]
async fn all_five_subagent_tools_are_gated_by_native_tool_gate_and_require_acting_as() {
    use std::sync::Mutex;

    const SUBAGENT_TOOLS: [&str; 5] =
        ["Delegate", "StopRun", "MessageRun", "SearchRuns", "ReadRun"];

    struct RecordingRefuseGate(Mutex<Vec<String>>);
    impl NativeToolGate for RecordingRefuseGate {
        fn check<'a>(
            &'a self,
            _: AgentSessionId,
            tool: &'a str,
            _: &'a serde_json::Value,
        ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
            self.0.lock().unwrap().push(tool.to_owned());
            Box::pin(async move { NativeToolVerdict::Refuse(format!("gate refused {tool}")) })
        }

        fn refuse_remote_mcp<'a>(
            &'a self,
            _: AgentSessionId,
            _: &'a str,
        ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
            Box::pin(async { None })
        }
    }

    struct EchoToolset(Mutex<Vec<(String, String, serde_json::Value)>>);
    impl AiToolSet<String> for EchoToolset {
        fn dispatch_tool_call<'a>(
            &'a self,
            _: String,
            request_context: RequestContext,
            tool_name: &'a str,
            json: &'a serde_json::Value,
        ) -> ai_toolset::ToolCallFuture<'a> {
            self.0.lock().unwrap().push((
                tool_name.to_owned(),
                request_context.user_id.to_string(),
                json.clone(),
            ));
            Box::pin(async { Ok(Ok(serde_json::json!({"ok": true}))) })
        }

        fn request_schemas(&self) -> Option<Vec<ai_toolset::RequestSchema>> {
            None
        }

        fn searchable_catalog(&self) -> Vec<ai_toolset::SearchableTool> {
            Vec::new()
        }

        fn searchable_toolset_names(&self) -> Vec<String> {
            Vec::new()
        }

        fn routing_description<'a>(&'a self, _: &'a str) -> Option<ai_toolset::ToolInfo> {
            None
        }
    }

    // 1. Every subagent tool schema must require `acting_as` (none are in UNGATED_NATIVE_TOOLS).
    for tool in SUBAGENT_TOOLS {
        assert!(
            !UNGATED_NATIVE_TOOLS.contains(&tool),
            "{tool} must never be in UNGATED_NATIVE_TOOLS"
        );
    }
    let gated_real = GatedToolSet {
        tools: NativeTools::new().delegating as Arc<dyn AiToolSet<InMemToolContext> + Send + Sync>,
        gate: Arc::new(RecordingRefuseGate(Mutex::new(Vec::new()))),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    };
    let schemas = gated_real.request_schemas().expect("delegating schemas");
    assert_eq!(schemas.len(), SUBAGENT_TOOLS.len());
    for schema in &schemas {
        assert!(
            schema.schema.as_value()["required"]
                .as_array()
                .unwrap()
                .contains(&serde_json::json!("acting_as")),
            "{} schema must require acting_as",
            schema.name
        );
    }

    // 2. When NativeToolGate refuses (non-owner denial or ScopedToolGate refusal),
    //    none of the 5 subagent tools can dispatch to the underlying toolset.
    let refuse_gate = Arc::new(RecordingRefuseGate(Mutex::new(Vec::new())));
    let inner_refused = Arc::new(EchoToolset(Mutex::new(Vec::new())));
    let gated_refused = GatedToolSet {
        tools: inner_refused.clone(),
        gate: refuse_gate.clone(),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    };
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    for tool in SUBAGENT_TOOLS {
        let outcome = gated_refused
            .dispatch_tool_call(
                "ctx".into(),
                RequestContext::new(owner.clone()),
                tool,
                &serde_json::json!({"acting_as": "owner", "task": "check"}),
            )
            .await
            .expect("tool lookup succeeds");
        let err = outcome.expect_err("refused gate must block subagent tool");
        assert!(err.description.contains(&format!("gate refused {tool}")));
    }
    assert_eq!(refuse_gate.0.lock().unwrap().as_slice(), SUBAGENT_TOOLS);
    assert!(
        inner_refused.0.lock().unwrap().is_empty(),
        "refused calls must never reach the underlying subagent toolset"
    );

    // 3. When NativeToolGate approves as owner (normal owner-prompted turn),
    //    all 5 subagent tools dispatch cleanly with `acting_as` stripped.
    let inner_allowed = Arc::new(EchoToolset(Mutex::new(Vec::new())));
    let gated_allowed = GatedToolSet {
        tools: inner_allowed.clone(),
        gate: Arc::new(SelectedActor(owner.clone())),
        session: AgentSessionId::new(),
        awaiting: Arc::default(),
        reviewed_tools: Vec::new(),
        remote: None,
    };
    for tool in SUBAGENT_TOOLS {
        let outcome = gated_allowed
            .dispatch_tool_call(
                "ctx".into(),
                RequestContext::new(owner.clone()),
                tool,
                &serde_json::json!({"acting_as": "owner", "task": "check"}),
            )
            .await
            .expect("tool lookup succeeds");
        assert!(outcome.is_ok(), "owner-approved {tool} should dispatch");
    }
    let dispatched = inner_allowed.0.lock().unwrap();
    assert_eq!(dispatched.len(), SUBAGENT_TOOLS.len());
    for ((name, user, args), expected) in dispatched.iter().zip(SUBAGENT_TOOLS) {
        assert_eq!(name, expected);
        assert_eq!(user, &owner.to_string());
        assert!(args.get("acting_as").is_none());
        assert_eq!(args["task"], "check");
    }
}

#[test]
fn unseen_delivery_never_delegates_even_when_flag_is_on() {
    use agent_inmem_core::engine::{ReplyDelivery, TurnPurpose};
    use agent_inmem_core::experiments::AgentExperiments;

    let enabled = AgentExperiments {
        subagent_orchestrator: true,
        ..Default::default()
    };
    assert!(should_delegate(
        TurnPurpose::Conversation,
        ReplyDelivery::Streamed,
        enabled
    ));
    assert!(should_delegate(
        TurnPurpose::Conversation,
        ReplyDelivery::Whole,
        enabled
    ));
    assert!(
        !should_delegate(TurnPurpose::Conversation, ReplyDelivery::Unseen, enabled),
        "ReplyDelivery::Unseen must preserve CodeModeOnly and never enter delegating mode"
    );
    assert!(!should_delegate(
        TurnPurpose::Subagent,
        ReplyDelivery::Whole,
        enabled
    ));
    assert!(!should_delegate(
        TurnPurpose::Summary,
        ReplyDelivery::Streamed,
        enabled
    ));
}

#[tokio::test]
async fn turn_experiment_resolution_skips_scope_query_when_flag_off_and_fails_closed_when_on() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    use agent_inmem_core::engine::{AwaitingUser, ReplyDelivery, TurnPurpose, TurnRequest};
    use agent_inmem_core::experiments::{
        AgentExperiments, ExperimentResolver, SessionScopeGuard, StaticExperiments,
    };

    struct CountingScopeGuard {
        scoped: AtomicBool,
        calls: AtomicUsize,
    }
    impl SessionScopeGuard for CountingScopeGuard {
        fn is_scoped(
            &self,
            _: AgentSessionId,
        ) -> std::pin::Pin<Box<dyn Future<Output = bool> + Send + '_>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let scoped = self.scoped.load(Ordering::SeqCst);
            Box::pin(async move { scoped })
        }
    }

    struct SequenceResolver {
        sequence: std::sync::Mutex<std::collections::VecDeque<AgentExperiments>>,
        calls: AtomicUsize,
    }
    impl ExperimentResolver for SequenceResolver {
        fn resolve<'a>(
            &'a self,
            _: &'a MacroUserIdStr<'_>,
        ) -> std::pin::Pin<Box<dyn Future<Output = AgentExperiments> + Send + 'a>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let next = self
                .sequence
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_default();
            Box::pin(async move { next })
        }
    }

    let make_req = |purpose: TurnPurpose, delivery: ReplyDelivery, owner: Owner| TurnRequest {
        rounds: Vec::new(),
        history_generation: 0,
        action_id: None,
        gemini: None,
        feature: ai_usage_core::AiFeature::AgentSession,
        delivery,
        purpose,
        session_id: AgentSessionId::new(),
        awaiting: Arc::new(AwaitingUser::default()),
        owner,
        model: "unused".into(),
        reasoning_effort: Default::default(),
        speed: Default::default(),
        identity: None,
        instructions: None,
        messages: Vec::new(),
        mcp_tools: None,
        cancel: CancellationToken::new(),
        user_input: None,
        reviewer: None,
        funding: agent_inmem_core::testing::macro_funding(),
        code_mode_kind: agent_code_mode_core::CodeModeKind::TypeScript,
    };
    let user_owner = || Owner::User(MacroUserIdStr::try_from_email("owner@example.com").unwrap());

    // 1. Flag-OFF conversation turn: resolves auto_skills/entity_routing, makes ZERO scope queries.
    let off_resolver = StaticExperiments(AgentExperiments {
        subagent_orchestrator: false,
        auto_skills: true,
        entity_routing: true,
        ..Default::default()
    });
    let scope_guard = CountingScopeGuard {
        scoped: AtomicBool::new(true),
        calls: AtomicUsize::new(0),
    };
    let resolved = resolve_turn_experiments(
        &off_resolver,
        Some(&scope_guard),
        &make_req(
            TurnPurpose::Conversation,
            ReplyDelivery::Streamed,
            user_owner(),
        ),
    )
    .await;
    assert!(!resolved.subagent_orchestrator);
    assert!(resolved.auto_skills);
    assert!(resolved.entity_routing);
    assert_eq!(
        scope_guard.calls.load(Ordering::SeqCst),
        0,
        "Flag-OFF turns must never query SessionScopeGuard"
    );

    // 2. Flag-ON on Summary, non-user owner, Subagent, and Unseen: ZERO scope queries, delegation OFF.
    let on_resolver = SequenceResolver {
        sequence: std::sync::Mutex::new(std::collections::VecDeque::from([
            AgentExperiments {
                subagent_orchestrator: true,
                auto_skills: true,
                entity_routing: true,
                first_delegate_sdk_guidance: true,
                ..Default::default()
            },
            AgentExperiments {
                subagent_orchestrator: true,
                auto_skills: true,
                entity_routing: true,
                ..Default::default()
            },
        ])),
        calls: AtomicUsize::new(0),
    };
    let summary = resolve_turn_experiments(
        &on_resolver,
        Some(&scope_guard),
        &make_req(TurnPurpose::Summary, ReplyDelivery::Streamed, user_owner()),
    )
    .await;
    assert_eq!(summary, AgentExperiments::default());
    let team = resolve_turn_experiments(
        &on_resolver,
        Some(&scope_guard),
        &make_req(
            TurnPurpose::Conversation,
            ReplyDelivery::Streamed,
            Owner::Team(uuid::Uuid::now_v7()),
        ),
    )
    .await;
    assert_eq!(team, AgentExperiments::default());
    assert_eq!(
        on_resolver.calls.load(Ordering::SeqCst),
        0,
        "Summary and non-user turns must not invoke ExperimentResolver"
    );

    let subagent = resolve_turn_experiments(
        &on_resolver,
        Some(&scope_guard),
        &make_req(TurnPurpose::Subagent, ReplyDelivery::Whole, user_owner()),
    )
    .await;
    assert!(!subagent.subagent_orchestrator);
    assert!(subagent.auto_skills);
    assert!(subagent.first_delegate_sdk_guidance);
    let unseen = resolve_turn_experiments(
        &on_resolver,
        Some(&scope_guard),
        &make_req(
            TurnPurpose::Conversation,
            ReplyDelivery::Unseen,
            user_owner(),
        ),
    )
    .await;
    assert!(!unseen.subagent_orchestrator);
    assert!(unseen.auto_skills);
    assert_eq!(
        scope_guard.calls.load(Ordering::SeqCst),
        0,
        "Subagent and Unseen turns clear delegation before consulting SessionScopeGuard"
    );

    // 3. Flag-ON normal conversation turn consults SessionScopeGuard: scoped -> disabled, unscoped -> enabled.
    let always_on = StaticExperiments(AgentExperiments {
        subagent_orchestrator: true,
        auto_skills: true,
        entity_routing: true,
        ..Default::default()
    });
    scope_guard.scoped.store(true, Ordering::SeqCst);
    let scoped = resolve_turn_experiments(
        &always_on,
        Some(&scope_guard),
        &make_req(
            TurnPurpose::Conversation,
            ReplyDelivery::Streamed,
            user_owner(),
        ),
    )
    .await;
    assert!(
        !scoped.subagent_orchestrator,
        "scoped session must fail closed with subagent_orchestrator=false"
    );
    assert!(scoped.auto_skills);
    assert_eq!(scope_guard.calls.load(Ordering::SeqCst), 1);

    scope_guard.scoped.store(false, Ordering::SeqCst);
    let unscoped = resolve_turn_experiments(
        &always_on,
        Some(&scope_guard),
        &make_req(
            TurnPurpose::Conversation,
            ReplyDelivery::Streamed,
            user_owner(),
        ),
    )
    .await;
    assert!(unscoped.subagent_orchestrator);
    assert_eq!(scope_guard.calls.load(Ordering::SeqCst), 2);

    // 4. Per-turn recovery & kill-switch semantics: turn 1 transient failure -> turn 2 recovery -> turn 3 kill-switch.
    let dynamic_resolver = SequenceResolver {
        sequence: std::sync::Mutex::new(std::collections::VecDeque::from([
            AgentExperiments::default(),
            AgentExperiments {
                subagent_orchestrator: false,
                auto_skills: true,
                entity_routing: true,
                ..Default::default()
            },
            AgentExperiments {
                subagent_orchestrator: false,
                auto_skills: false,
                entity_routing: false,
                ..Default::default()
            },
        ])),
        calls: AtomicUsize::new(0),
    };
    let req = make_req(
        TurnPurpose::Conversation,
        ReplyDelivery::Streamed,
        user_owner(),
    );
    let turn1 = resolve_turn_experiments(&dynamic_resolver, Some(&scope_guard), &req).await;
    let turn2 = resolve_turn_experiments(&dynamic_resolver, Some(&scope_guard), &req).await;
    let turn3 = resolve_turn_experiments(&dynamic_resolver, Some(&scope_guard), &req).await;
    assert!(!turn1.auto_skills && !turn1.entity_routing);
    assert!(turn2.auto_skills && turn2.entity_routing);
    assert!(!turn3.auto_skills && !turn3.entity_routing);
}
