use agent_runtime_protocol_core::action::AgentAction;
use bot_id::{BotId, MACRO_CODER_BOT_ID};
use channel_sender::ChannelSender;
use channels_core::broker_events::ChannelMessagePostedMetadata;
use channels_core::models::ChannelType;
use chrono::Utc;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use messages_core::events::MessagePostedMetadata;
use messages_core::models::MessageParent;
use trigger_context::{
    AddressedBy, ContextAttachment, ContextMessage, ContextPerson, ContextThread,
    DiscussionContext, DiscussionSurface, FollowUpContext, ReplyTarget, TaskAssignedContext,
    TaskSnapshot, TriggerContext,
};
use {agent_session_core::model::AgentMcpServers, agent_session_core::model::AgentSessionId};
use {
    agent_trigger_core::broker_events::AgentAssignedToTaskEvent,
    agent_trigger_core::broker_events::AgentBotMentionedEvent,
    agent_trigger_core::broker_events::AgentConversationMessageEvent,
    agent_trigger_core::broker_events::AgentMentionedEvent,
    agent_trigger_core::broker_events::AgentTriggerTopicEvent,
    agent_trigger_core::broker_events::ChannelEventMetadata,
    agent_trigger_core::broker_events::ExistingAgentSessionEvent,
    agent_trigger_core::broker_events::NewAgentSessionEvent,
    agent_trigger_core::broker_events::ThreadEventMetadata,
    agent_trigger_core::broker_events::ThreadMessageKind,
};

use super::*;
use crate::model::{
    AgentKind, AgentRuntimeConfig, HarnessCommand, MentionOrigin, OpenSession, SessionOrigin,
    StaticFileLinks,
};
use agent_runtime_protocol_core::action::PromptAttachment;
use channels_core::broker_events::ChannelEventAttachment;

fn mention_origin(open: &OpenSession) -> &MentionOrigin {
    let SessionOrigin::Mention(origin) = &open.origin else {
        panic!("expected a mention origin");
    };
    origin
}

fn runtime(kind: AgentKind) -> Option<AgentRuntimeConfig> {
    Some(AgentRuntimeConfig {
        kind,
        model: "configured-model".to_owned(),
        harness: match kind {
            AgentKind::Cursor => "cursor",
            AgentKind::CodexCloud => "codex-cloud",
            AgentKind::InMemory => "in-memory",
            AgentKind::SandboxedCoder => "opencode",
            AgentKind::External => "byoa",
        }
        .to_owned(),
        instructions: "configured instructions".to_owned(),
        mcp_servers: AgentMcpServers::OwnerConnections,
    })
}

fn links() -> StaticFileLinks {
    StaticFileLinks::new("https://static.example/")
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("asker@macro.com").expect("a valid user id")
}

/// A channel post in the channel-only shape channel triggers travel in.
fn message(sender: ChannelSender<'static>) -> ChannelMessagePostedMetadata {
    ChannelMessagePostedMetadata {
        channel_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(2),
        thread_id: None,
        sender,
        triggered_by: None,
        channel_type: ChannelType::Public,
        content: "@claude fix the tests".to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn document() -> MessageParent {
    MessageParent::parse("document", "doc-1").unwrap()
}

/// A document discussion post, which only the parent-aware shape carries.
fn document_message(sender: ChannelSender<'static>) -> MessagePostedMetadata {
    MessagePostedMetadata {
        silent: false,
        parent: document(),
        message_id: Uuid::from_u128(2),
        thread_id: None,
        root_id: Uuid::from_u128(2),
        sender,
        triggered_by: None,
        content: "@claude fix the tests".to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn mentioned(bot: BotId, sender: ChannelSender<'static>) -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: bot,
            message: message(sender),
            context: None,
        },
    ))
}

fn channel_message(bot: BotId) -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(ChannelEventMetadata {
        bot_id: bot,
        session_id: AgentSessionId::TEST_A,
        kind: ThreadMessageKind::MentionThread,
        message: message(ChannelSender::new_from_user(user())),
        context: None,
    }))
}

#[test]
fn a_mention_for_our_bot_opens_a_session() {
    let routed = route_agent_trigger(
        mentioned(BotId::TEST_A, ChannelSender::new_from_user(user())),
        runtime(AgentKind::InMemory),
        &links(),
        None,
    )
    .expect("a mention for our bot should yield work");

    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(open.bot_id, BotId::TEST_A);
    assert_eq!(open.runtime.kind, AgentKind::InMemory);
    assert_eq!(open.runtime.model, "configured-model");
    assert_eq!(open.runtime.instructions, "configured instructions");
    assert_eq!(mention_origin(&open).message_id, Uuid::from_u128(2));
    // A top-level mention roots its own thread.
    assert_eq!(mention_origin(&open).thread_id, Uuid::from_u128(2));
    assert_eq!(mention_origin(&open).sender, user());
    assert_eq!(mention_origin(&open).content, "@claude fix the tests");
}

#[test]
fn a_threaded_mention_answers_into_its_thread() {
    let thread = Uuid::from_u128(9);
    let mut event = message(ChannelSender::new_from_user(user()));
    event.thread_id = Some(thread);
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: event,
            context: None,
        },
    ));

    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) =
        route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None)
            .expect("the mention should yield work")
    else {
        panic!("a new-session event should open");
    };
    assert_eq!(mention_origin(&open).thread_id, thread);
}

#[test]
fn a_foreign_bots_open_is_skipped() {
    assert_eq!(
        route_agent_trigger(
            mentioned(BotId::TEST_A, ChannelSender::new_from_user(user())),
            None,
            &links(),
            None,
        )
        .unwrap_err(),
        Skipped::ForeignBot
    );
}

#[test]
fn an_unresolved_existing_session_is_treated_as_external() {
    assert!(matches!(
        route_agent_trigger(channel_message(MACRO_CODER_BOT_ID), None, &links(), None),
        Ok(RoutedTrigger::Announce(_, _))
    ));
}

#[test]
fn an_unattributed_bot_mention_is_skipped() {
    assert_eq!(
        route_agent_trigger(
            mentioned(BotId::TEST_A, ChannelSender::new_from_bot(BotId::TEST_B)),
            runtime(AgentKind::InMemory),
            &links(),
            None,
        )
        .unwrap_err(),
        Skipped::MissingInvokingUser
    );
}

#[test]
fn any_user_mention_can_open_a_managed_agent() {
    let user = MacroUserIdStr::try_from_email("asker@example.com").expect("a valid user id");

    assert!(matches!(
        route_agent_trigger(
            mentioned(BotId::TEST_A, ChannelSender::new_from_user(user)),
            runtime(AgentKind::InMemory),
            &links(),
            None,
        ),
        Ok(RoutedTrigger::Command(_, HarnessCommand::Open(_)))
    ));
}

#[test]
fn a_managed_channel_message_forwards_to_its_session() {
    let routed = route_agent_trigger(
        channel_message(MACRO_CODER_BOT_ID),
        runtime(AgentKind::SandboxedCoder),
        &links(),
        None,
    )
    .expect("a channel event for our bot should yield work");

    let RoutedTrigger::Command(session_id, HarnessCommand::Deliver(deliver)) = routed else {
        panic!("a managed existing-session event should deliver");
    };
    assert_eq!(session_id, AgentSessionId::TEST_A);
    assert_eq!(deliver.actor, Some(user()));
    assert_eq!(
        deliver.action,
        AgentAction::prompt("@claude fix the tests"),
        "a channel message becomes a prompt"
    );
    // Offered rather than decided here: whether this is the session's own
    // channel is not knowable from the event alone.
    let announce = deliver.announce.expect("a channel prompt offers an origin");
    assert_eq!(
        announce.parent,
        messages_core::models::MessageParent::Channel(Uuid::from_u128(1))
    );
    assert_eq!(announce.thread_id, Uuid::from_u128(2));
    assert_eq!(announce.message_id, Uuid::from_u128(2));
}

#[test]
fn an_external_channel_message_announces_only() {
    // The external bot's own runtime delivers the prompt; this deployment
    // only posts the chip, whichever bot it manages itself.
    let routed = route_agent_trigger(
        channel_message(BotId::TEST_A),
        runtime(AgentKind::External),
        &links(),
        None,
    )
    .expect("an external existing-session event should yield work");

    let RoutedTrigger::Announce(session_id, prompt) = routed else {
        panic!("an external existing-session event should announce");
    };
    assert_eq!(session_id, AgentSessionId::TEST_A);
    assert_eq!(prompt.bot_id, BotId::TEST_A);
    assert_eq!(prompt.sender, user());
    assert_eq!(prompt.content, "@claude fix the tests");
    assert_eq!(
        prompt.origin.parent,
        messages_core::models::MessageParent::Channel(Uuid::from_u128(1))
    );
    assert_eq!(prompt.origin.thread_id, Uuid::from_u128(2));
}

#[test]
fn an_unattributed_bot_external_channel_message_is_skipped() {
    let event = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: message(ChannelSender::new_from_bot(BotId::TEST_B)),
            context: None,
        },
    ));
    assert_eq!(
        route_agent_trigger(event, runtime(AgentKind::External), &links(), None).unwrap_err(),
        Skipped::MissingInvokingUser
    );
}

fn channel_message_from(bot: BotId, sender: ChannelSender<'static>) -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(ChannelEventMetadata {
        bot_id: bot,
        session_id: AgentSessionId::TEST_A,
        kind: ThreadMessageKind::MentionThread,
        message: message(sender),
        context: None,
    }))
}

/// Document triggers arrive in the parent-aware shape and route on their
/// document parent, opening and announcing like a channel mention would.
#[test]
fn a_document_mention_opens_and_follows_up_on_its_document() {
    let opened =
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
            bot_id: BotId::TEST_A,
            message: document_message(ChannelSender::new_from_user(user())),
            context: None,
        }));
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) =
        route_agent_trigger(opened, runtime(AgentKind::InMemory), &links(), None)
            .expect("a document mention for our bot should open")
    else {
        panic!("a new-session event should open");
    };
    assert_eq!(mention_origin(&open).parent, document());
    assert_eq!(mention_origin(&open).thread_id, Uuid::from_u128(2));

    let followed =
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
            bot_id: MACRO_CODER_BOT_ID,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: document_message(ChannelSender::new_from_user(user())),
            context: None,
        }));
    let RoutedTrigger::Announce(session_id, prompt) =
        route_agent_trigger(followed, None, &links(), None)
            .expect("an external follow-up announces")
    else {
        panic!("an external existing-session event should announce");
    };
    assert_eq!(session_id, AgentSessionId::TEST_A);
    assert_eq!(prompt.origin.parent, document());
}

fn assigned_to_task() -> AgentTriggerTopicEvent {
    AgentTriggerTopicEvent::New(NewAgentSessionEvent::AssignedToTask(
        AgentAssignedToTaskEvent {
            origin: trigger_context::TriggerOrigin::Unknown,
            bot_id: BotId::TEST_A,
            parent: document(),
            discussion_id: Uuid::from_u128(2),
            actor: user(),
            prompt: "Complete the assigned task".to_owned(),
            context: None,
        },
    ))
}

#[test]
fn assigning_a_managed_agent_opens_on_the_task_discussion() {
    let event = assigned_to_task();
    assert_eq!(agent_trigger_bot_id(&event), Some(BotId::TEST_A));
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) =
        route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None)
            .expect("a managed assignment opens a session")
    else {
        panic!("an assignment should open a session");
    };
    assert_eq!(open.bot_id, BotId::TEST_A);
    let SessionOrigin::TaskAssignment(origin) = open.origin else {
        panic!("an assignment must retain its own origin");
    };
    assert_eq!(origin.parent, document());
    assert_eq!(origin.discussion_id, Uuid::from_u128(2));
    assert_eq!(origin.actor, user());
    assert_eq!(origin.prompt, "Complete the assigned task");
}

/// With the task in the context, the prompt is only what to do with it, so
/// the task body is not sent to the agent twice.
#[test]
fn an_assignment_with_context_prompts_with_instructions_and_carries_the_task() {
    let context = TriggerContext::TaskAssigned(TaskAssignedContext {
        task: TaskSnapshot {
            id: "doc".to_owned(),
            title: "Fix the scroll".to_owned(),
            markdown: "The popover scrolls the page.".to_owned(),
            status: None,
            priority: None,
            start: None,
            due: None,
            assignees: Vec::new(),
            project: None,
        },
        assigned_by: ContextPerson {
            id: "macro|user@example.com".to_owned(),
            name: "user@example.com".to_owned(),
            email: Some("user@example.com".to_owned()),
        },
        assigned_at: chrono::DateTime::UNIX_EPOCH,
        discussion_id: Uuid::from_u128(2),
    });
    let AgentTriggerTopicEvent::New(NewAgentSessionEvent::AssignedToTask(mut assigned)) =
        assigned_to_task()
    else {
        unreachable!();
    };
    assigned.context = Some(context.clone());
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::AssignedToTask(assigned));

    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) =
        route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None)
            .expect("a managed assignment opens a session")
    else {
        panic!("an assignment should open a session");
    };
    let SessionOrigin::TaskAssignment(origin) = open.origin else {
        panic!("an assignment must retain its own origin");
    };
    assert_eq!(
        origin.prompt,
        agent_trigger_core::task_assignment::assignment_instructions(&document())
    );
    assert_eq!(origin.context, Some(context));
}

/// A follow-up's context rides on the delivery, to be composed at dispatch.
#[test]
fn a_managed_follow_up_carries_its_context_to_delivery() {
    let context = TriggerContext::FollowUp(FollowUpContext {
        addressed_by: AddressedBy::Inferred,
        confidence: Some(72),
        discussion: DiscussionContext {
            agent_request: None,
            surface: DiscussionSurface::DocumentComment {
                id: "doc".to_owned(),
                name: "Spec".to_owned(),
                anchor: None,
            },
            prompt_message_id: Uuid::from_u128(2),
            sender: ContextPerson {
                id: "macro|user@example.com".to_owned(),
                name: "user@example.com".to_owned(),
                email: Some("user@example.com".to_owned()),
            },
            reply_target: ReplyTarget::Thread {
                root_id: Uuid::from_u128(2),
            },
            thread: None,
            channel: Vec::new(),
        },
    });
    let followed =
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::Inferred,
            message: document_message(ChannelSender::new_from_user(user())),
            context: Some(context.clone()),
        }));

    let RoutedTrigger::Command(_, HarnessCommand::Deliver(deliver)) =
        route_agent_trigger(followed, runtime(AgentKind::InMemory), &links(), None)
            .expect("a managed follow-up delivers")
    else {
        panic!("a managed follow-up should deliver");
    };
    assert_eq!(deliver.context, Some(context));
}

#[test]
fn assigning_an_external_agent_leaves_session_creation_to_its_runtime() {
    assert_eq!(
        route_agent_trigger(
            assigned_to_task(),
            runtime(AgentKind::External),
            &links(),
            None,
        )
        .unwrap_err(),
        Skipped::ForeignBot,
    );
}

#[test]
fn task_discussion_followups_keep_the_managed_and_external_session_origin() {
    let thread_id = Uuid::from_u128(7);
    let message_id = Uuid::from_u128(8);
    let followed =
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: MessagePostedMetadata {
                silent: false,
                message_id,
                thread_id: Some(thread_id),
                root_id: thread_id,
                content: "Include a regression test".to_owned(),
                ..document_message(ChannelSender::new_from_user(user()))
            },
            context: None,
        }));
    let RoutedTrigger::Command(session_id, HarnessCommand::Deliver(deliver)) = route_agent_trigger(
        followed.clone(),
        runtime(AgentKind::InMemory),
        &links(),
        None,
    )
    .expect("a managed follow-up delivers") else {
        panic!("a managed follow-up should deliver");
    };
    assert_eq!(session_id, AgentSessionId::TEST_A);
    assert_eq!(
        deliver.action,
        AgentAction::prompt("Include a regression test")
    );
    let origin = deliver.announce.expect("a task follow-up announces");
    assert_eq!(origin.parent, document());
    assert_eq!(origin.thread_id, thread_id);
    assert_eq!(origin.message_id, message_id);

    let RoutedTrigger::Announce(session_id, prompt) =
        route_agent_trigger(followed, runtime(AgentKind::External), &links(), None)
            .expect("an external follow-up announces")
    else {
        panic!("an external follow-up should announce");
    };
    assert_eq!(session_id, AgentSessionId::TEST_A);
    assert_eq!(prompt.origin.parent, document());
    assert_eq!(prompt.origin.thread_id, thread_id);
    assert_eq!(prompt.origin.message_id, message_id);
}

#[test]
fn any_user_can_follow_up_to_their_cursor_session() {
    let user = MacroUserIdStr::try_from_email("asker@example.com").expect("a valid user id");
    assert!(matches!(
        route_agent_trigger(
            channel_message_from(bot_id::CURSOR_BOT_ID, ChannelSender::new_from_user(user)),
            runtime(AgentKind::Cursor),
            &links(),
            None,
        ),
        Ok(RoutedTrigger::Command(_, HarnessCommand::Deliver(_)))
    ));
}

/// Managed sessions accept follow-ups from channel users regardless of email domain.
#[test]
fn any_user_can_follow_up_to_a_coder_session() {
    let user = MacroUserIdStr::try_from_email("asker@example.com").expect("a valid user id");
    let routed = route_agent_trigger(
        channel_message_from(MACRO_CODER_BOT_ID, ChannelSender::new_from_user(user)),
        runtime(AgentKind::SandboxedCoder),
        &links(),
        None,
    )
    .expect("channel users may follow up");
    assert!(matches!(
        routed,
        RoutedTrigger::Command(_, HarnessCommand::Deliver(_))
    ));
}

#[test]
fn a_bot_authored_follow_up_to_a_managed_session_still_delivers() {
    let routed = route_agent_trigger(
        channel_message_from(
            MACRO_CODER_BOT_ID,
            ChannelSender::new_from_bot(BotId::TEST_B),
        ),
        runtime(AgentKind::SandboxedCoder),
        &links(),
        None,
    )
    .expect("explicit bot mentions continue to reach managed sessions");

    let RoutedTrigger::Command(_, HarnessCommand::Deliver(deliver)) = routed else {
        panic!("a managed bot-authored follow-up should deliver");
    };
    assert_eq!(deliver.actor, None);
}

fn attached(entity_type: &str, id: u128) -> ChannelEventAttachment {
    ChannelEventAttachment {
        attachment_id: Uuid::from_u128(id),
        entity_type: entity_type.to_owned(),
        entity_id: Uuid::from_u128(id).to_string(),
        created_at: Utc::now(),
    }
}

fn message_with_files(sender: ChannelSender<'static>) -> ChannelMessagePostedMetadata {
    ChannelMessagePostedMetadata {
        attachments: vec![
            attached("static/image", 0x10),
            // Documents reach the agent as mentions, never as file links.
            attached("document", 0x11),
            attached("static/video", 0x12),
            attached("static/audio", 0x13),
        ],
        ..message(sender)
    }
}

fn julia() -> ContextPerson {
    ContextPerson {
        id: "macro|julia@example.com".to_owned(),
        name: "Julia".to_owned(),
        email: Some("julia@example.com".to_owned()),
    }
}

fn context_message(id: u128, content: &str, attachments: Vec<ContextAttachment>) -> ContextMessage {
    ContextMessage {
        id: Uuid::from_u128(id),
        author: julia(),
        content: content.to_owned(),
        posted_at: Utc::now(),
        attachments,
    }
}

fn image_attachment(entity_id: &str) -> ContextAttachment {
    ContextAttachment {
        entity_type: "static/image".to_owned(),
        entity_id: entity_id.to_owned(),
        url: None,
    }
}

/// A mention whose own message has no files, on a thread whose root does.
fn thread_root_image_context(root_file: &str) -> TriggerContext {
    TriggerContext::Mentioned(DiscussionContext {
        agent_request: None,
        surface: DiscussionSurface::Channel {
            id: Uuid::from_u128(1),
            name: Some("eng".to_owned()),
            channel_type: trigger_context::ChannelType::Public,
        },
        prompt_message_id: Uuid::from_u128(2),
        sender: julia(),
        reply_target: ReplyTarget::Thread {
            root_id: Uuid::from_u128(1),
        },
        thread: Some(ContextThread {
            root_id: Uuid::from_u128(1),
            messages: vec![
                context_message(
                    1,
                    "We need agent templates",
                    vec![image_attachment(root_file)],
                ),
                context_message(2, "@cursor look", vec![]),
            ],
            messages_omitted: false,
        }),
        channel: Vec::new(),
    })
}

fn image_link(entity_id: Uuid) -> PromptAttachment {
    PromptAttachment::new(format!("https://static.example/file/{entity_id}"), "image")
        .mime_type("image/*")
}

/// The files a message carries reach the agent with its words - as links
/// it can fetch, since the static file service is where the bytes live.
#[test]
fn a_mention_with_attached_files_opens_with_them_as_prompt_attachments() {
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: message_with_files(ChannelSender::new_from_user(user())),
            context: None,
        },
    ));
    let routed = route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(
        mention_origin(&open).attachments,
        vec![
            PromptAttachment::new(
                format!("https://static.example/file/{}", Uuid::from_u128(0x10)),
                "image",
            )
            .mime_type("image/*"),
            PromptAttachment::new(
                format!("https://static.example/file/{}", Uuid::from_u128(0x12)),
                "video",
            )
            .mime_type("video/*"),
            PromptAttachment::new(
                format!("https://static.example/file/{}", Uuid::from_u128(0x13)),
                "audio",
            )
            .mime_type("audio/*"),
        ]
    );
}

#[test]
fn a_managed_channel_message_with_files_delivers_them_as_prompt_attachments() {
    let event = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: MACRO_CODER_BOT_ID,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: message_with_files(ChannelSender::new_from_user(user())),
            context: None,
        },
    ));
    let routed =
        route_agent_trigger(event, runtime(AgentKind::SandboxedCoder), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Deliver(deliver)) = routed else {
        panic!("a managed existing-session event should deliver");
    };
    let AgentAction::Prompt(prompt) = deliver.action else {
        panic!("a channel message becomes a prompt");
    };
    assert_eq!(prompt.prompt, "@claude fix the tests");
    assert_eq!(
        prompt.attachments.len(),
        3,
        "the document is not a file link"
    );
    assert_eq!(prompt.attachments[0].mime_type.as_deref(), Some("image/*"));
    assert_eq!(prompt.attachments[1].mime_type.as_deref(), Some("video/*"));
    assert_eq!(prompt.attachments[2].mime_type.as_deref(), Some("audio/*"));
}

#[test]
fn a_mention_without_files_still_carries_the_thread_root_image() {
    const ROOT_FILE: &str = "9ec21122-4bd8-473f-bfb0-21d2e6e5f03b";
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: message(ChannelSender::new_from_user(user())),
            context: Some(thread_root_image_context(ROOT_FILE)),
        },
    ));
    let routed = route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(
        mention_origin(&open).attachments,
        vec![
            PromptAttachment::new(format!("https://static.example/file/{ROOT_FILE}"), "image",)
                .mime_type("image/*")
        ]
    );
}

#[test]
fn a_mention_image_is_listed_before_the_thread_root_and_deduped() {
    let mention_id = Uuid::from_u128(0x10);
    let root_id = Uuid::from_u128(0x20);
    let mut posted = message_with_files(ChannelSender::new_from_user(user()));
    posted.attachments.truncate(1);
    let mut context = thread_root_image_context(&root_id.to_string());
    if let TriggerContext::Mentioned(discussion) = &mut context {
        discussion.thread.as_mut().unwrap().messages[1]
            .attachments
            .push(image_attachment(&mention_id.to_string()));
    }
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: posted,
            context: Some(context),
        },
    ));
    let routed = route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(
        mention_origin(&open).attachments,
        vec![image_link(mention_id), image_link(root_id)]
    );
}

/// The session saw its thread's files on its first turn; a follow-up only
/// sends its own, while the context still names every file by URL.
#[test]
fn a_follow_up_sends_only_its_own_files_and_links_the_thread_in_context() {
    const ROOT_FILE: &str = "9ec21122-4bd8-473f-bfb0-21d2e6e5f03b";
    let event = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: MACRO_CODER_BOT_ID,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: message(ChannelSender::new_from_user(user())),
            context: Some(thread_root_image_context(ROOT_FILE)),
        },
    ));
    let routed =
        route_agent_trigger(event, runtime(AgentKind::SandboxedCoder), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Deliver(deliver)) = routed else {
        panic!("a managed existing-session event should deliver");
    };
    let AgentAction::Prompt(prompt) = deliver.action else {
        panic!("a channel message becomes a prompt");
    };
    assert_eq!(prompt.attachments, vec![]);
    let Some(TriggerContext::Mentioned(discussion)) = deliver.context else {
        panic!("the context travels with the prompt");
    };
    assert_eq!(
        discussion.thread.unwrap().messages[0].attachments,
        vec![ContextAttachment {
            entity_type: "static/image".to_owned(),
            entity_id: ROOT_FILE.to_owned(),
            url: Some(format!("https://static.example/file/{ROOT_FILE}")),
        }]
    );
}

#[test]
fn thread_files_on_a_prompt_cap_at_eight() {
    let mut context = thread_root_image_context(&Uuid::from_u128(0).to_string());
    if let TriggerContext::Mentioned(discussion) = &mut context {
        discussion.thread.as_mut().unwrap().messages[0].attachments = (0..10)
            .map(|index| image_attachment(&Uuid::from_u128(index).to_string()))
            .collect();
    }
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: message(ChannelSender::new_from_user(user())),
            context: Some(context),
        },
    ));
    let routed = route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(mention_origin(&open).attachments.len(), 8);
    assert_eq!(
        mention_origin(&open).attachments[0].uri,
        format!("https://static.example/file/{}", Uuid::from_u128(0))
    );
}

#[test]
fn conversation_messages_route_to_every_configured_runtime() {
    let session_id = AgentSessionId::TEST_A;
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::ConversationMessage(
        AgentConversationMessageEvent {
            bot_id: BotId::TEST_A,
            session_id,
            message: document_message(ChannelSender::new_from_user(user())),
            context: None,
        },
    ));
    assert_eq!(
        route_agent_trigger(event.clone(), None, &links(), None).unwrap_err(),
        Skipped::ForeignBot,
    );
    for kind in [
        AgentKind::InMemory,
        AgentKind::SandboxedCoder,
        AgentKind::External,
    ] {
        let routed = route_agent_trigger(event.clone(), runtime(kind), &links(), None).unwrap();
        let RoutedTrigger::Command(id, HarnessCommand::ConversationMessage(open)) = routed else {
            panic!("a conversation message should reach its reserved session");
        };
        assert_eq!(id, session_id);
        assert_eq!(open.runtime.kind, kind);
    }
}

#[test]
fn a_conversation_message_without_files_still_carries_the_thread_root_image() {
    const ROOT_FILE: &str = "9ec21122-4bd8-473f-bfb0-21d2e6e5f03b";
    let session_id = AgentSessionId::TEST_A;
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::ConversationMessage(
        AgentConversationMessageEvent {
            bot_id: BotId::TEST_A,
            session_id,
            message: document_message(ChannelSender::new_from_user(user())),
            context: Some(thread_root_image_context(ROOT_FILE)),
        },
    ));
    let routed = route_agent_trigger(event, runtime(AgentKind::InMemory), &links(), None).unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::ConversationMessage(open)) = routed else {
        panic!("a conversation message should reach its reserved session");
    };
    assert_eq!(
        mention_origin(&open).attachments,
        vec![
            PromptAttachment::new(format!("https://static.example/file/{ROOT_FILE}"), "image")
                .mime_type("image/*")
        ]
    );
}

#[test]
fn attributed_bot_mentions_keep_the_user_for_open_and_follow_up() {
    for (source, target, kind) in [
        (
            bot_id::MACRO_NEW_BOT_ID,
            bot_id::CURSOR_BOT_ID,
            AgentKind::Cursor,
        ),
        (
            bot_id::CURSOR_BOT_ID,
            bot_id::MACRO_NEW_BOT_ID,
            AgentKind::InMemory,
        ),
    ] {
        let mut posted = message(ChannelSender::new_from_bot(source));
        posted.triggered_by = Some(user().to_string());
        let open = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
            AgentBotMentionedEvent {
                bot_id: target,
                message: posted.clone(),
                context: None,
            },
        ));
        let RoutedTrigger::Command(_, HarnessCommand::Open(open)) =
            route_agent_trigger(open, runtime(kind), &links(), None).unwrap()
        else {
            panic!("expected an open");
        };
        assert_eq!(open.bot_id, target);
        assert_eq!(mention_origin(&open).sender, user());
        let follow_up = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
            ChannelEventMetadata {
                bot_id: target,
                session_id: AgentSessionId::TEST_A,
                kind: ThreadMessageKind::MentionThread,
                message: posted,
                context: None,
            },
        ));
        let RoutedTrigger::Command(id, HarnessCommand::Deliver(deliver)) =
            route_agent_trigger(follow_up, runtime(kind), &links(), None).unwrap()
        else {
            panic!("expected a follow-up");
        };
        assert_eq!(id, AgentSessionId::TEST_A);
        assert_eq!(deliver.actor, Some(user()));
    }
}

/// A mention a routine run's change made opens a session that keeps the
/// run's cascade, so the agent's work stays in the run's chain.
#[test]
fn a_mention_from_a_routine_run_opens_a_session_in_its_chain() {
    let cascade = agent_attribution::Cascade::root(Uuid::from_u128(7), Uuid::from_u128(8));
    let routed = route_agent_trigger(
        mentioned(BotId::TEST_A, ChannelSender::new_from_user(user())),
        runtime(AgentKind::InMemory),
        &links(),
        Some(cascade),
    )
    .unwrap();
    let RoutedTrigger::Command(_, HarnessCommand::Open(open)) = routed else {
        panic!("a new-session event should open");
    };
    assert_eq!(open.cascade, Some(cascade));
}
