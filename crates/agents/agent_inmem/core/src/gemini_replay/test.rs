use super::*;
use agent_loop::types::{AssistantMessagePart, ChatMessageContent};
use sha2::{Digest, Sha256};

const HYDROGEN: &str = "google/gemini-4-hydrogen";

fn user(text: &str, id: i64) -> HistoryEntry {
    HistoryEntry::User {
        prompt: UserPrompt::text(text),
        request_id: RequestId::Number(id),
    }
}

fn answer(text: &str) -> HistoryEntry {
    HistoryEntry::Assistant(vec![AssistantMessagePart::Text {
        text: text.to_owned(),
    }])
}

/// State a text-only response saying `text` saved on `model`.
fn saved(model: &str, text: &str) -> HistoryEntry {
    let visible = serde_json::to_vec(&(text, Vec::<serde_json::Value>::new())).unwrap();
    let digest: [u8; 32] = Sha256::digest(visible).into();
    HistoryEntry::GeminiReplay(
        serde_json::from_value(serde_json::json!({
            "model": model,
            "responses": [{"digest": digest, "parts": [
                {"Text": {"bytes": text.len(), "signature": "c2lnbmF0dXJl"}}
            ]}]
        }))
        .unwrap(),
    )
}

fn texts(turn: &GeminiTurn) -> Vec<String> {
    turn.messages
        .iter()
        .map(|message| match &message.content {
            ChatMessageContent::Text(text) => text.clone(),
            ChatMessageContent::AssistantMessageParts(parts) => format!("{parts:?}"),
        })
        .collect()
}

fn plain(history: &[HistoryEntry], prompt: &UserPrompt) -> Vec<String> {
    texts(&GeminiTurn {
        messages: messages_for_turn(history, prompt),
        ..GeminiTurn::empty()
    })
}

const MODELS: [&str; 3] = [
    HYDROGEN,
    agent_loop::GEMINI_4_NEON,
    agent_loop::GEMINI_4_CARBON,
];

#[test]
fn turns_without_valid_state_replay_unsigned_beside_signed_ones() {
    for model in MODELS {
        let history = [
            // From before replay state existed.
            user("one", 1),
            answer("first"),
            // State that no longer matches what the log recorded.
            user("two", 2),
            answer("second"),
            saved(model, "something else"),
            user("three", 3),
            answer("third"),
            saved(model, "third"),
        ];
        let turn = GeminiTurn::new(&history, &UserPrompt::text("four"));
        assert_eq!(turn.assistant_turns, 3);
        assert_eq!((turn.missing, turn.invalid), (1, 1));
        assert_eq!(texts(&turn).len(), 7);
        // The latest turn is signed, but earlier ones still fall back.
        assert_eq!(
            turn.start(AgentSessionId::new(), model),
            Some(ReplayFallback::Invalid)
        );

        let latest = GeminiTurn::new(&history[5..], &UserPrompt::text("four"));
        assert_eq!(latest.start(AgentSessionId::new(), model), None);
        let missing = GeminiTurn::new(&history[..2], &UserPrompt::text("two"));
        assert_eq!(
            missing.start(AgentSessionId::new(), model),
            Some(ReplayFallback::Missing)
        );
    }
}

#[test]
fn a_model_switch_replays_the_other_models_turns_unsigned() {
    for (from, to) in [
        (agent_loop::GEMINI_4_NEON, HYDROGEN),
        (HYDROGEN, agent_loop::GEMINI_4_CARBON),
        (agent_loop::GEMINI_4_CARBON, agent_loop::GEMINI_4_NEON),
    ] {
        let history = [user("one", 1), answer("first"), saved(from, "first")];
        let turn = GeminiTurn::new(&history, &UserPrompt::text("two"));
        // The turn still runs, and saves state for the new model.
        assert_eq!(
            turn.start(AgentSessionId::new(), to),
            Some(ReplayFallback::OtherModel)
        );
        let again = GeminiTurn::new(&history, &UserPrompt::text("two"));
        assert_eq!(again.start(AgentSessionId::new(), from), None);
    }
}

#[test]
fn a_summary_replays_unsigned_and_keeps_the_plain_history_shape() {
    let history = [
        HistoryEntry::Summary("Earlier work.".to_owned()),
        user("one", 1),
        answer("first"),
        saved(HYDROGEN, "first"),
    ];
    let prompt = UserPrompt::text("two");
    let turn = GeminiTurn::new(&history, &prompt);
    assert_eq!(texts(&turn), plain(&history, &prompt));
    assert_eq!(
        turn.start(AgentSessionId::new(), HYDROGEN),
        Some(ReplayFallback::Compacted)
    );
}

#[test]
fn a_history_without_state_matches_the_plain_history() {
    for model in MODELS {
        let history = [
            user("one", 1),
            answer("first"),
            user("two", 2),
            answer("second"),
        ];
        let prompt = UserPrompt::text("three");
        let turn = GeminiTurn::new(&history, &prompt);
        assert_eq!(texts(&turn), plain(&history, &prompt));
        assert_eq!(
            turn.start(AgentSessionId::new(), model),
            Some(ReplayFallback::Missing)
        );
    }
}

#[test]
fn a_new_session_has_nothing_to_fall_back_from() {
    let turn = GeminiTurn::new(&[], &UserPrompt::text("hello"));
    assert_eq!(turn.start(AgentSessionId::new(), HYDROGEN), None);
}

#[test]
fn user_messages_come_from_the_resolved_history() {
    let history = [
        user("one", 1),
        HistoryEntry::Assistant(vec![AssistantMessagePart::Text {
            text: "first".to_owned(),
        }]),
        saved(HYDROGEN, "first"),
    ];
    let prompt = UserPrompt::text("two");
    let mut turn = GeminiTurn::new(&history, &prompt);
    // As the attachment layer leaves them, with images inlined.
    let resolved = messages_for_turn(
        &[user("one, resolved", 1), answer("first")],
        &UserPrompt::text("two, resolved"),
    );
    let messages = turn.take_messages(resolved);
    let texts: Vec<_> = messages
        .iter()
        .map(|message| message.content.message_text())
        .collect();
    assert_eq!(texts, ["one, resolved", "first", "two, resolved"]);

    // History that does not line up keeps the resolved messages.
    let mut turn = GeminiTurn::new(&history, &prompt);
    let resolved = messages_for_turn(&[], &UserPrompt::text("only"));
    assert_eq!(turn.take_messages(resolved).len(), 1);
}
