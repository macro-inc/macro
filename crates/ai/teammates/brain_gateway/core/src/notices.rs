//! Where screen notices go in a request, per provider: after everything
//! already in the conversation, as the user's, so a turn that answers tool
//! calls still starts with its results. The frames themselves come from the
//! host ([`super::ports::ScreenNotices`]).

use serde_json::{Map, Value, json};

use super::request::Operation;

#[cfg(test)]
mod test;

/// Put `frames` last in `body`, sent as `operation`. Returns whether they
/// went in: a body with nowhere to put them goes as it came.
pub fn insert(operation: Operation, body: &mut Map<String, Value>, frames: &[String]) -> bool {
    if frames.is_empty() {
        return false;
    }
    match operation {
        Operation::Responses => responses(body, frames),
        Operation::GenerateContent | Operation::StreamGenerateContent => gemini(body, frames),
    }
}

/// OpenAI Responses: one more user message item at the end of `input`, after
/// any `function_call_output` items. A string `input` is the user's first
/// message.
fn responses(body: &mut Map<String, Value>, frames: &[String]) -> bool {
    let notice = json!({
        "type": "message",
        "role": "user",
        "content": frames
            .iter()
            .map(|frame| json!({ "type": "input_text", "text": frame }))
            .collect::<Vec<_>>(),
    });
    let items = match body.get_mut("input").map(Value::take) {
        Some(Value::String(text)) => vec![json!({ "role": "user", "content": text })],
        // A compaction request's trigger must stay its last item: the
        // notices wait for the next request.
        Some(Value::Array(items))
            if !items.is_empty() && !items.last().is_some_and(is_compaction_trigger) =>
        {
            items
        }
        other => {
            if let Some(other) = other {
                body.insert("input".to_owned(), other);
            }
            return false;
        }
    };
    body.insert(
        "input".to_owned(),
        Value::Array(items.into_iter().chain([notice]).collect()),
    );
    true
}

/// OpenAI's input item that asks for the conversation to be compacted.
const OPENAI_COMPACTION_TRIGGER: &str = "compaction_trigger";

fn is_compaction_trigger(item: &Value) -> bool {
    item.get("type").and_then(Value::as_str) == Some(OPENAI_COMPACTION_TRIGGER)
}

/// Gemini: more `text` parts in the last `contents` turn when it is the
/// user's (after any `functionResponse` parts), or one more user turn.
fn gemini(body: &mut Map<String, Value>, frames: &[String]) -> bool {
    let Some(contents) = body
        .get_mut("contents")
        .and_then(Value::as_array_mut)
        .filter(|contents| !contents.is_empty())
    else {
        return false;
    };
    let parts: Vec<Value> = frames
        .iter()
        .map(|frame| json!({ "text": frame }))
        .collect();
    let users_turn = contents.last().is_some_and(|last| {
        last.get("role").and_then(Value::as_str) == Some("user")
            && last.get("parts").is_some_and(Value::is_array)
    });
    let existing = contents
        .last_mut()
        .filter(|_| users_turn)
        .and_then(|last| last.get_mut("parts"))
        .and_then(Value::as_array_mut);
    if let Some(existing) = existing {
        existing.extend(parts);
    } else {
        contents.push(json!({ "role": "user", "parts": parts }));
    }
    true
}
