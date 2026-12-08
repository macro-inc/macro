use super::*;

use channel_sender::ChannelSender;
use chrono::Utc;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::json;

fn sender() -> ChannelSender<'static> {
    ChannelSender::new_from_user(
        MacroUserIdStr::parse_from_str("macro|agent-trigger@macro.com")
            .expect("valid user id")
            .into_owned(),
    )
}

fn channel_message() -> ChannelMessagePostedMetadata {
    ChannelMessagePostedMetadata {
        channel_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(2),
        thread_id: None,
        sender: sender(),
        triggered_by: None,
        channel_type: ChannelType::Private,
        content: "hello".to_owned(),
        mentions: vec![],
        attachments: vec![ChannelEventAttachment {
            attachment_id: Uuid::from_u128(9),
            entity_type: "document".to_owned(),
            entity_id: "doc".to_owned(),
            created_at: Utc::now(),
        }],
        created_at: Utc::now(),
    }
}

fn posted(parent: MessageParent, thread_id: Option<Uuid>) -> MessagePostedMetadata {
    MessagePostedMetadata {
        silent: false,
        parent,
        message_id: Uuid::from_u128(2),
        thread_id,
        root_id: thread_id.unwrap_or(Uuid::from_u128(2)),
        sender: sender(),
        triggered_by: None,
        content: "hello".to_owned(),
        mentions: vec![],
        attachments: vec![],
        created_at: Utc::now(),
    }
}

fn document() -> MessageParent {
    MessageParent::parse("document", "doc-1").unwrap()
}

#[test]
fn serializes_a_new_top_level_mention() {
    let event = AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
        AgentBotMentionedEvent {
            bot_id: BotId::TEST_A,
            message: channel_message(),
            context: None,
        },
    ));

    let value = serde_json::to_value(event).expect("serialize event");

    assert_eq!(value["event_type"], "agent_trigger.new");
    assert_eq!(value["metadata"]["source"], "top_level_mentioned");
    assert_eq!(value["metadata"]["bot_id"], json!(BotId::TEST_A));
}

#[test]
fn serializes_an_existing_channel_event() {
    let event = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: channel_message(),
            context: None,
        },
    ));

    let value = serde_json::to_value(event).expect("serialize event");

    assert_eq!(value["event_type"], "agent_trigger.existing");
    assert_eq!(value["metadata"]["source"], "channel");
    assert_eq!(
        value["metadata"]["session_id"],
        json!(AgentSessionId::TEST_A)
    );
}

/// The channel-only variants are the first schema version's wire shape; a
/// consumer built against it must keep decoding what the trigger publishes
/// for channel parents, so the topic never bumps its version for them.
#[test]
fn channel_events_keep_the_first_schema_versions_shape() {
    assert_eq!(AgentTriggerTopicEvent::SCHEMA_VERSION, 1);
    let event = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: channel_message(),
            context: None,
        },
    ));
    let value = serde_json::to_value(&event).expect("serialize event");
    let message = &value["metadata"]["message"];
    assert_eq!(message["channel_id"], json!(Uuid::from_u128(1)));
    assert_eq!(message["channel_type"], "private");
    assert!(
        message.get("parent").is_none(),
        "the channel shape names no parent"
    );
    assert!(message.get("root_id").is_none());

    let decoded: AgentTriggerTopicEvent = serde_json::from_value(value).expect("decode");
    assert_eq!(decoded, event);
}

#[test]
fn parent_aware_events_name_their_parent_and_are_new_variants() {
    let event =
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::MentionThread,
            message: posted(document(), None),
            context: None,
        }));
    let value = serde_json::to_value(&event).expect("serialize event");
    assert_eq!(value["metadata"]["source"], "thread");
    assert_eq!(value["metadata"]["message"]["parent"]["type"], "document");

    let opened =
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
            bot_id: BotId::TEST_A,
            message: posted(document(), None),
            context: None,
        }));
    let value = serde_json::to_value(&opened).expect("serialize event");
    assert_eq!(value["metadata"]["source"], "mentioned");
}

#[test]
fn task_assignment_round_trips_and_opens_on_its_discussion() {
    let message = MessagePostedMetadata {
        silent: false,
        content: "Complete the assigned task".to_owned(),
        ..posted(document(), None)
    };
    let assigned = NewAgentSessionEvent::AssignedToTask(AgentAssignedToTaskEvent {
        origin: trigger_context::TriggerOrigin::Unknown,
        bot_id: BotId::TEST_A,
        parent: message.parent.clone(),
        discussion_id: message.message_id,
        actor: message.sender.as_user().unwrap().clone(),
        prompt: message.content.clone(),
        context: None,
    });
    let published = AgentSessionMacroEvent::new_session(assigned.clone());
    assert_eq!(published.key(), BotId::TEST_A.to_string());
    assert_eq!(published.event().event.bot_id(), Some(BotId::TEST_A));
    assert!(assigned.requested().is_none());
    assert!(assigned.mention().is_none());

    let value = serde_json::to_value(&published.event().event).expect("serialize assignment");
    assert_eq!(value["event_type"], "agent_trigger.new");
    assert_eq!(value["metadata"]["source"], "assigned_to_task");
    assert_eq!(value["metadata"]["parent"]["type"], "document");
    let decoded: AgentTriggerTopicEvent =
        serde_json::from_value(value).expect("deserialize assignment");
    assert_eq!(decoded, published.event().event);
}

/// Consumers read both shapes through one view: the channel shape converts
/// to a channel parent, the parent-aware shape passes through.
#[test]
fn accessors_present_both_shapes_as_parent_aware_messages() {
    let from_channel = NewAgentSessionEvent::TopLevelMentioned(AgentBotMentionedEvent {
        bot_id: BotId::TEST_A,
        message: channel_message(),
        context: None,
    })
    .mention()
    .expect("a recognised shape");
    assert_eq!(from_channel.bot_id, BotId::TEST_A);
    assert_eq!(
        from_channel.message.parent,
        MessageParent::Channel(Uuid::from_u128(1))
    );
    assert_eq!(from_channel.message.root_id, Uuid::from_u128(2));
    assert_eq!(
        from_channel.message.attachments[0].attachment_id,
        Uuid::from_u128(9)
    );

    let from_document = ExistingAgentSessionEvent::Thread(ThreadEventMetadata {
        bot_id: BotId::TEST_B,
        session_id: AgentSessionId::TEST_B,
        kind: ThreadMessageKind::Inferred,
        message: posted(document(), Some(Uuid::from_u128(7))),
        context: None,
    })
    .session_message()
    .expect("a recognised shape");
    assert_eq!(from_document.session_id, AgentSessionId::TEST_B);
    assert_eq!(from_document.kind, ThreadMessageKind::Inferred);
    assert_eq!(from_document.message.parent, document());

    let topic = AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
        ChannelEventMetadata {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::ExplicitReply,
            message: channel_message(),
            context: None,
        },
    ));
    assert_eq!(topic.bot_id(), Some(BotId::TEST_A));
}

/// A decision on a channel parent takes the channel-only shape, carrying the
/// channel's type; one on a document takes the parent-aware shape.
#[test]
fn decisions_take_the_wire_shape_their_parent_needs() {
    let channel = MessageParent::Channel(Uuid::from_u128(1));
    let opened = AgentSessionMacroEvent::from_decision(
        TriggerDecision::Open {
            bot_id: BotId::TEST_A,
            message: posted(channel.clone(), None),
        },
        Some(ChannelType::Team),
        None,
    )
    .expect("a channel type was supplied");
    assert_eq!(opened.key(), BotId::TEST_A.to_string());
    let AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(mentioned)) =
        &opened.event().event
    else {
        panic!("a channel mention takes the channel-only shape: {opened:?}");
    };
    assert_eq!(mentioned.message.channel_id, Uuid::from_u128(1));
    assert_eq!(mentioned.message.channel_type, ChannelType::Team);
    assert_eq!(mentioned.message.thread_id, None);

    let followed = AgentSessionMacroEvent::from_decision(
        TriggerDecision::Existing {
            bot_id: BotId::TEST_A,
            session_id: AgentSessionId::TEST_A,
            kind: ThreadMessageKind::Inferred,
            confidence: Some(80),
            message: posted(channel.clone(), Some(Uuid::from_u128(7))),
        },
        Some(ChannelType::Public),
        None,
    )
    .expect("a channel type was supplied");
    let AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(metadata)) =
        &followed.event().event
    else {
        panic!("a channel follow-up takes the channel-only shape: {followed:?}");
    };
    assert_eq!(metadata.kind, ThreadMessageKind::Inferred);
    assert_eq!(metadata.message.thread_id, Some(Uuid::from_u128(7)));

    let document_opened = AgentSessionMacroEvent::from_decision(
        TriggerDecision::Open {
            bot_id: BotId::TEST_B,
            message: posted(document(), None),
        },
        None,
        None,
    )
    .expect("documents need no channel type");
    assert!(matches!(
        &document_opened.event().event,
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::Mentioned(mentioned))
            if mentioned.message.parent == document()
    ));
    let document_followed = AgentSessionMacroEvent::from_decision(
        TriggerDecision::Existing {
            bot_id: BotId::TEST_B,
            session_id: AgentSessionId::TEST_B,
            kind: ThreadMessageKind::ExplicitReply,
            confidence: None,
            message: posted(document(), Some(Uuid::from_u128(7))),
        },
        Some(ChannelType::Public),
        None,
    )
    .expect("a stray channel type is ignored for documents");
    assert!(matches!(
        &document_followed.event().event,
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Thread(metadata))
            if metadata.session_id == AgentSessionId::TEST_B
    ));

    assert_eq!(
        AgentSessionMacroEvent::from_decision(
            TriggerDecision::Open {
                bot_id: BotId::TEST_A,
                message: posted(channel, None),
            },
            None,
            None,
        )
        .unwrap_err(),
        MissingChannelType {
            channel_id: Uuid::from_u128(1)
        }
    );
}

#[test]
fn channel_shape_round_trips_through_the_parent_aware_post() {
    let original = channel_message();
    let parent_aware = posted_from_channel_event(&original);
    assert_eq!(parent_aware.root_id, original.message_id);
    let back = channel_event_from_posted(&parent_aware, Uuid::from_u128(1), ChannelType::Private);
    assert_eq!(back, original);
}

#[test]
fn event_names_match_the_wire() {
    use strum::IntoEnumIterator as _;

    // Subscribers filter on these names, so the serde tag is the contract and
    // `AgentTriggerEventName` must agree with it variant for variant.
    let wire_names: Vec<String> = [
        AgentTriggerTopicEvent::New(NewAgentSessionEvent::TopLevelMentioned(
            AgentBotMentionedEvent {
                bot_id: BotId::TEST_A,
                message: channel_message(),
                context: None,
            },
        )),
        AgentTriggerTopicEvent::Existing(ExistingAgentSessionEvent::Channel(
            ChannelEventMetadata {
                bot_id: BotId::TEST_A,
                session_id: AgentSessionId::TEST_A,
                kind: ThreadMessageKind::MentionThread,
                message: channel_message(),
                context: None,
            },
        )),
    ]
    .into_iter()
    .map(|event| serde_json::to_value(event).expect("serialize event")["event_type"].to_string())
    .collect();
    let names: Vec<String> = AgentTriggerEventName::iter()
        .map(|name| serde_json::Value::String(name.to_string()).to_string())
        .collect();

    assert_eq!(names, wire_names);
}

#[test]
fn channel_kinds_round_trip_in_snake_case() {
    for (kind, wire) in [
        (ThreadMessageKind::MentionThread, "mention_thread"),
        (ThreadMessageKind::ExplicitReply, "explicit_reply"),
        (ThreadMessageKind::Inferred, "inferred"),
    ] {
        let value = serde_json::to_value(kind).expect("serialize kind");
        assert_eq!(value, json!(wire));
        let parsed: ThreadMessageKind = serde_json::from_value(value).expect("deserialize kind");
        assert_eq!(parsed, kind);
    }
}

/// A turn of an agent's private conversation travels with why it was called,
/// and the conversation's own history stands in for the channel around it.
#[test]
fn a_conversation_turn_carries_its_trigger_without_the_channel() {
    let person = trigger_context::ContextPerson {
        id: "macro|agent-trigger@macro.com".to_owned(),
        name: "agent-trigger@macro.com".to_owned(),
        email: None,
    };
    let discussion = trigger_context::DiscussionContext {
        agent_request: None,
        surface: trigger_context::DiscussionSurface::Channel {
            id: Uuid::from_u128(1),
            name: None,
            channel_type: trigger_context::ChannelType::DirectMessage,
        },
        prompt_message_id: Uuid::from_u128(2),
        sender: person.clone(),
        reply_target: trigger_context::ReplyTarget::None,
        thread: None,
        channel: vec![trigger_context::ContextThread {
            root_id: Uuid::from_u128(3),
            messages: vec![trigger_context::ContextMessage {
                id: Uuid::from_u128(3),
                author: person,
                content: "an earlier turn".to_owned(),
                posted_at: Utc::now(),
                attachments: Vec::new(),
            }],
            messages_omitted: false,
        }],
    };
    let decision = TriggerDecision::ConversationMessage {
        bot_id: BotId::TEST_A,
        session_id: AgentSessionId::TEST_A,
        message: posted(MessageParent::Channel(Uuid::from_u128(1)), None),
    };

    let context = crate::context::discussion_trigger(&decision, discussion.clone());
    assert_eq!(
        context,
        TriggerContext::Conversation(trigger_context::DiscussionContext {
            channel: Vec::new(),
            ..discussion
        })
    );

    let event = AgentSessionMacroEvent::from_decision(
        decision,
        Some(ChannelType::DirectMessage),
        Some(context.clone()),
    )
    .expect("a channel type was supplied");
    let AgentTriggerTopicEvent::New(NewAgentSessionEvent::ConversationMessage(turn)) =
        &event.event().event
    else {
        panic!("a conversation turn keeps its own shape: {event:?}");
    };
    assert_eq!(turn.context, Some(context));
    let wire = serde_json::to_value(&event.event().event).expect("serialize event");
    assert_eq!(wire["metadata"]["source"], "conversation_message");
    assert_eq!(wire["metadata"]["context"]["kind"], "conversation");
    assert!(wire["metadata"]["context"].get("channel").is_none());
}

#[test]
fn a_mention_is_attributed_to_whoever_posted_it() {
    let message = posted(document(), None);
    let by_person = NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
        bot_id: BotId::TEST_A,
        message: message.clone(),
        context: None,
    });
    let TriggerOrigin::Mentioned { by, message_id } = by_person.origin() else {
        panic!("expected a mention");
    };
    assert_eq!(message_id, message.message_id);
    assert!(matches!(by, Caller::Person { .. }));

    let user = MacroUserIdStr::try_from_email("user@example.com").unwrap();
    let by_agent = NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
        bot_id: BotId::TEST_A,
        message: MessagePostedMetadata {
            silent: false,
            sender: ChannelSender::new_from_bot(BotId::TEST_B),
            triggered_by: Some(user.as_ref().to_owned()),
            ..message.clone()
        },
        context: None,
    });
    let TriggerOrigin::Mentioned { by, .. } = by_agent.origin() else {
        panic!("expected a mention");
    };
    assert_eq!(
        by,
        Caller::Agent(AgentActor {
            bot: BotId::TEST_B,
            on_behalf_of: user,
            lineage: Lineage::Unattributed,
        })
    );

    let unprompted = NewAgentSessionEvent::Mentioned(AgentMentionedEvent {
        bot_id: BotId::TEST_A,
        message: MessagePostedMetadata {
            silent: false,
            sender: ChannelSender::new_from_bot(BotId::TEST_B),
            triggered_by: None,
            ..message
        },
        context: None,
    });
    assert_eq!(unprompted.origin(), TriggerOrigin::Unknown);
}
