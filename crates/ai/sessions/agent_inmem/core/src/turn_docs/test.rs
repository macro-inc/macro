use agent_code_mode_core::SelectedDocumentation;
use agent_loop::types::{ChatMessage, ChatMessageContent, Role};
use agent_session_core::model::AgentSessionId;

use super::{SessionDocs, inject};

#[test]
fn turn_overrides_replay_the_ordinary_documentation_on_the_next_request() {
    let baseline = SessionDocs::default();
    let experiment = SessionDocs::default();
    let session = AgentSessionId::new();
    let task = "List my meetings".to_owned();
    let inline = SelectedDocumentation {
        catalog: Some("Catalog".to_owned()),
        entities: vec!["\n## Calendar index".to_owned()],
    };
    let routed = SelectedDocumentation {
        catalog: Some("Catalog".to_owned()),
        entities: vec!["\n## Calendar index\n## Calendar guide".to_owned()],
    };
    let first = baseline.add(session, std::slice::from_ref(&task), inline.clone());
    assert_eq!(
        SessionDocs::default().add_with_turn_override(
            session,
            std::slice::from_ref(&task),
            inline.clone(),
            None,
        ),
        first
    );
    assert_eq!(
        experiment.add_with_turn_override(
            session,
            std::slice::from_ref(&task),
            inline,
            Some(routed.clone()),
        ),
        vec![(0, routed.render())]
    );

    let requests = [task, "Include cancellations".to_owned()];
    let follow_up = SelectedDocumentation::default();
    assert_eq!(
        experiment.add_with_turn_override(session, &requests, follow_up.clone(), None),
        baseline.add(session, &requests, follow_up)
    );
}

#[test]
fn each_request_keeps_the_documentation_it_received_in_place() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();
    docs.add(
        session,
        &["find my notes".to_owned()],
        SelectedDocumentation {
            catalog: Some("catalog\n".to_owned()),
            entities: vec!["\n## documents".to_owned()],
        },
    );
    let received = docs.add(
        session,
        &[
            "find my notes".to_owned(),
            "make a task for each".to_owned(),
        ],
        SelectedDocumentation {
            catalog: Some("catalog\n".to_owned()),
            entities: vec!["\n## tasks".to_owned()],
        },
    );
    let mut messages = vec![
        ChatMessage {
            content: ChatMessageContent::Text("find my notes".to_owned()),
            role: Role::User,
            attachments: None,
        },
        ChatMessage {
            content: ChatMessageContent::Text("Found three.".to_owned()),
            role: Role::Assistant,
            attachments: None,
        },
        ChatMessage {
            content: ChatMessageContent::Text("make a task for each".to_owned()),
            role: Role::User,
            attachments: None,
        },
    ];

    inject(&mut messages, &received);

    assert_eq!(
        messages[0].content,
        ChatMessageContent::Text(
            "find my notes\n\n<macro_sdk>\ncatalog\n\n## documents</macro_sdk>\n".to_owned()
        )
    );
    assert_eq!(
        messages[1].content,
        ChatMessageContent::Text("Found three.".to_owned())
    );
    assert_eq!(
        messages[2].content,
        ChatMessageContent::Text(
            "make a task for each\n\n<macro_sdk>\n\n## tasks</macro_sdk>\n".to_owned()
        )
    );
}

#[test]
fn documentation_any_earlier_request_holds_is_not_sent_again() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();
    docs.add(
        session,
        &["a".to_owned()],
        SelectedDocumentation {
            catalog: Some("catalog\n".to_owned()),
            entities: vec!["\n## documents".to_owned()],
        },
    );
    docs.add(
        session,
        &["a".to_owned(), "b".to_owned()],
        SelectedDocumentation {
            catalog: Some("catalog\n".to_owned()),
            entities: vec!["\n## tasks".to_owned()],
        },
    );

    let received = docs.add(
        session,
        &["a".to_owned(), "b".to_owned(), "c".to_owned()],
        SelectedDocumentation {
            catalog: Some("catalog\n".to_owned()),
            entities: vec!["\n## tasks".to_owned(), "\n## documents".to_owned()],
        },
    );

    assert_eq!(
        received,
        vec![
            (
                0,
                "\n<macro_sdk>\ncatalog\n\n## documents</macro_sdk>\n".to_owned()
            ),
            (1, "\n<macro_sdk>\n\n## tasks</macro_sdk>\n".to_owned()),
        ]
    );
}

#[test]
fn a_request_that_runs_again_replaces_what_it_received() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();
    docs.add(
        session,
        &["a".to_owned()],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## documents".to_owned()],
        },
    );
    docs.add(
        session,
        &["a".to_owned(), "b".to_owned()],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## tasks".to_owned()],
        },
    );

    let received = docs.add(
        session,
        &["a".to_owned(), "b".to_owned()],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## emails".to_owned()],
        },
    );

    assert_eq!(
        received,
        vec![
            (0, "\n<macro_sdk>\n\n## documents</macro_sdk>\n".to_owned()),
            (1, "\n<macro_sdk>\n\n## emails</macro_sdk>\n".to_owned()),
        ]
    );
}

#[test]
fn a_summary_that_replaced_earlier_requests_forgets_their_documentation() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();
    docs.add(
        session,
        &["a".to_owned()],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## documents".to_owned()],
        },
    );
    docs.add(
        session,
        &["a".to_owned(), "b".to_owned()],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## tasks".to_owned()],
        },
    );

    let received = docs.add(
        session,
        &[
            "The conversation so far, summarized:".to_owned(),
            "b".to_owned(),
            "c".to_owned(),
        ],
        SelectedDocumentation {
            catalog: None,
            entities: vec!["\n## documents".to_owned(), "\n## tasks".to_owned()],
        },
    );

    assert_eq!(
        received,
        vec![
            (1, "\n<macro_sdk>\n\n## tasks</macro_sdk>\n".to_owned()),
            (2, "\n<macro_sdk>\n\n## documents</macro_sdk>\n".to_owned()),
        ]
    );
}

#[test]
fn a_turn_without_documentation_records_nothing() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();

    let received = docs.add(session, &["a".to_owned()], SelectedDocumentation::default());

    assert_eq!(received, Vec::new());
}

/// The regression behind whole-conversation cache writes: a session's
/// documentation once passed a byte budget and every earlier request lost
/// its own, which changed the request ahead of the whole history. However
/// much a session's requests hold, each turn's first request to the model
/// begins with the previous turn's last request, byte for byte, for every
/// provider: they all build their request from these messages.
#[test]
fn each_turn_extends_the_previous_turns_request_byte_for_byte() {
    let docs = SessionDocs::default();
    let session = AgentSessionId::new();
    let catalog = "Use the real Macro SDK.\nAvailable entities:\n".to_owned();
    let index = |name: &str| format!("\n## {name}\n{}", format!("{name}.get(id)\n").repeat(3000));
    let selections = [
        vec![index("documents")],
        vec![index("tasks"), index("documents")],
        vec![index("email")],
        vec![index("calendar"), index("tasks")],
        vec![index("channels")],
    ];
    let mut history: Vec<ChatMessage> = Vec::new();
    let mut requests: Vec<String> = Vec::new();
    let mut previous: Option<Vec<String>> = None;
    let mut held = 0usize;
    for (turn, entities) in selections.into_iter().enumerate() {
        let request = format!("request {turn}");
        requests.push(request.clone());
        history.push(ChatMessage {
            content: ChatMessageContent::Text(request),
            role: Role::User,
            attachments: None,
        });
        let received = docs.add(
            session,
            &requests,
            SelectedDocumentation {
                catalog: Some(catalog.clone()),
                entities,
            },
        );
        held = received.iter().map(|(_, docs)| docs.len()).sum();
        let mut model_copy: Vec<ChatMessage> = history
            .iter()
            .map(|message| ChatMessage {
                content: message.content.clone(),
                role: message.role,
                attachments: None,
            })
            .collect();
        inject(&mut model_copy, &received);
        // The messages every provider's request is built from, as the turn
        // engine converts them after injecting the documentation.
        let sent: Vec<String> = agent_loop::to_rig_messages_limited(
            &model_copy,
            &agent_loop::ToolResultLimit::default(),
        )
        .iter()
        .map(|message| serde_json::to_string(message).unwrap())
        .collect();

        if let Some(previous) = &previous {
            assert_eq!(
                sent[..previous.len()].concat(),
                previous.concat(),
                "turn {turn} changed the prefix of turn {}",
                turn - 1
            );
        }
        history.push(ChatMessage {
            content: ChatMessageContent::Text(format!("reply {turn}")),
            role: Role::Assistant,
            attachments: None,
        });
        previous = Some(sent);
    }
    assert!(held > 128 * 1024, "only {held} bytes of documentation held");
}
