use super::*;
use agent::types::{AssistantMessagePart, ChatMessageContent};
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

#[test]
fn turns_without_valid_state_replay_unsigned_beside_signed_ones() {
    let history = [
        // From before replay state existed.
        user("one", 1),
        answer("first"),
        // State that no longer matches what the log recorded.
        user("two", 2),
        answer("second"),
        saved(HYDROGEN, "something else"),
        user("three", 3),
        answer("third"),
        saved(HYDROGEN, "third"),
    ];
    let turn = GeminiTurn::new(&history, &UserPrompt::text("four"));
    assert_eq!(turn.assistant_turns, 3);
    assert_eq!(turn.latest, LatestTurn::Saved(HYDROGEN.to_owned()));
    assert_eq!(texts(&turn).len(), 7);
    let start = turn.replay.start(HYDROGEN);
    assert_eq!(start.signed_turns, 1);

    let missing = GeminiTurn::new(&history[..2], &UserPrompt::text("two"));
    assert_eq!(
        missing.latest,
        LatestTurn::Unsigned(ReplayFallback::Missing)
    );
    let invalid = GeminiTurn::new(&history[..5], &UserPrompt::text("three"));
    assert_eq!(
        invalid.latest,
        LatestTurn::Unsigned(ReplayFallback::Invalid)
    );
}

#[test]
fn a_model_switch_replays_the_other_models_turns_unsigned() {
    let history = [
        user("one", 1),
        answer("first"),
        saved("google/gemini-4-neon", "first"),
    ];
    let turn = GeminiTurn::new(&history, &UserPrompt::text("two"));
    let start = turn.replay.start(HYDROGEN);
    assert_eq!(start.signed_turns, 0);
    assert_eq!(start.other_model_turns, 1);
    // The turn still runs, and saves state for the new model.
    turn.start(AgentSessionId::new(), HYDROGEN);
}

#[test]
fn a_summary_replays_unsigned_and_keeps_the_plain_history_shape() {
    let history = [
        HistoryEntry::Summary("Earlier work.".to_owned()),
        user("one", 1),
    ];
    let prompt = UserPrompt::text("two");
    let turn = GeminiTurn::new(&history, &prompt);
    assert_eq!(turn.latest, LatestTurn::Unsigned(ReplayFallback::Compacted));
    assert_eq!(texts(&turn), plain(&history, &prompt));
}

#[test]
fn a_history_without_state_matches_the_plain_history() {
    let history = [
        user("one", 1),
        answer("first"),
        user("two", 2),
        answer("second"),
    ];
    let prompt = UserPrompt::text("three");
    let turn = GeminiTurn::new(&history, &prompt);
    assert_eq!(texts(&turn), plain(&history, &prompt));
    assert_eq!(turn.replay.start(HYDROGEN).signed_turns, 0);
}
