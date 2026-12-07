//! The prompt-prefix suite's wire side: each provider's scripted responses,
//! and what each provider caches of a request.

use super::Provider;
use crate::test::agent_loop::util::sse;
use serde_json::{Value, json};

/// One scripted model response.
pub(super) enum Reply {
    /// Thinks, then calls these tools at once: (call id, tool, arguments).
    Calls(Vec<(&'static str, &'static str, Value)>),
    /// Thinks, then answers.
    Text(&'static str),
}

/// `reply` as `provider` streams it. `n` numbers the session's responses, so
/// item ids and signatures differ between them as they do on the wire.
pub(super) fn render(provider: Provider, n: usize, reply: &Reply) -> String {
    match provider {
        Provider::Anthropic => anthropic_sse(n, reply),
        Provider::Responses => responses_sse(n, reply),
        Provider::ChatCompletions => chat_completions_sse(n, reply),
        Provider::Gemini => gemini_sse(n, reply),
    }
}

fn anthropic_sse(n: usize, reply: &Reply) -> String {
    let mut events = vec![
        json!({"type": "message_start", "message": {"id": format!("msg_{n}"), "type": "message", "role": "assistant", "model": "claude-sonnet-5-5", "content": [], "stop_reason": null, "usage": {"input_tokens": 1, "output_tokens": 0}}}),
        json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": "", "signature": ""}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": format!("Plan {n}.")}}),
        json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": format!("signature-{n}")}}),
        json!({"type": "content_block_stop", "index": 0}),
    ];
    let stop_reason = match reply {
        Reply::Calls(calls) => {
            for (index, (id, name, arguments)) in calls.iter().enumerate() {
                let index = index + 1;
                events.push(json!({"type": "content_block_start", "index": index, "content_block": {"type": "tool_use", "id": id, "name": name, "input": {}}}));
                events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "input_json_delta", "partial_json": arguments.to_string()}}));
                events.push(json!({"type": "content_block_stop", "index": index}));
            }
            "tool_use"
        }
        Reply::Text(text) => {
            events.push(json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}));
            events.push(json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": text}}));
            events.push(json!({"type": "content_block_stop", "index": 1}));
            "end_turn"
        }
    };
    events.push(json!({"type": "message_delta", "delta": {"stop_reason": stop_reason}, "usage": {"output_tokens": 1}}));
    events.push(json!({"type": "message_stop"}));
    sse(&events)
}

fn responses_sse(n: usize, reply: &Reply) -> String {
    let mut items = vec![json!({
        "type": "reasoning",
        "id": format!("rs_{n}"),
        "summary": [],
        "content": [],
        "encrypted_content": format!("opaque-reasoning-{n}"),
        "status": "completed",
    })];
    match reply {
        Reply::Calls(calls) => {
            for (id, name, arguments) in calls {
                items.push(json!({
                    "type": "function_call",
                    "id": format!("fc_{id}"),
                    "call_id": id,
                    "name": name,
                    "arguments": arguments.to_string(),
                    "status": "completed",
                }));
            }
        }
        Reply::Text(text) => items.push(json!({
            "type": "message",
            "id": format!("msg_{n}"),
            "role": "assistant",
            "status": "completed",
            "content": [{"type": "output_text", "text": text, "annotations": []}],
        })),
    }
    let mut events = Vec::new();
    for (index, item) in items.iter().enumerate() {
        if item["type"] == "message" {
            events.push(json!({
                "type": "response.output_text.delta",
                "item_id": item["id"],
                "output_index": index,
                "content_index": 0,
                "sequence_number": events.len(),
                "delta": item["content"][0]["text"],
            }));
        }
        events.push(json!({
            "type": "response.output_item.done",
            "output_index": index,
            "sequence_number": events.len(),
            "item": item,
        }));
    }
    events.push(json!({
        "type": "response.completed",
        "sequence_number": events.len(),
        "response": {
            "id": format!("resp_{n}"),
            "object": "response",
            "created_at": 0,
            "status": "completed",
            "model": "gpt-6.2-sol",
            "output": [],
            "tools": [],
            "usage": {"input_tokens": 1, "output_tokens": 1, "total_tokens": 2},
        },
    }));
    sse(&events)
}

fn chat_completions_sse(n: usize, reply: &Reply) -> String {
    let chunk = |choice: Value| json!({"id": format!("chatcmpl-{n}"), "object": "chat.completion.chunk", "created": 0, "model": "kimi-k3", "choices": [choice]});
    let mut chunks = Vec::new();
    let finish_reason = match reply {
        Reply::Calls(calls) => {
            for (index, (id, name, arguments)) in calls.iter().enumerate() {
                chunks.push(chunk(json!({"index": 0, "delta": {"role": "assistant", "tool_calls": [
                    {"index": index, "id": id, "type": "function", "function": {"name": name, "arguments": arguments.to_string()}},
                ]}, "finish_reason": null})));
            }
            "tool_calls"
        }
        Reply::Text(text) => {
            chunks.push(chunk(
                json!({"index": 0, "delta": {"role": "assistant", "content": text}, "finish_reason": null}),
            ));
            "stop"
        }
    };
    chunks.push(chunk(
        json!({"index": 0, "delta": {}, "finish_reason": finish_reason}),
    ));
    let mut body: String = chunks
        .iter()
        .map(|chunk| format!("data: {chunk}\n\n"))
        .collect();
    body.push_str("data: [DONE]\n\n");
    body
}

fn gemini_sse(n: usize, reply: &Reply) -> String {
    let mut parts: Vec<Value> = match reply {
        Reply::Calls(calls) => calls
            .iter()
            .map(|(id, name, arguments)| {
                json!({"functionCall": {"id": id, "name": name, "args": arguments}})
            })
            .collect(),
        Reply::Text(text) => vec![json!({"text": text})],
    };
    // Gemini signs a response's first part.
    parts[0]["thoughtSignature"] = json!(format!("c2lnbmF0dXJl{n}"));
    let event = json!({
        "responseId": format!("response-{n}"),
        "candidates": [{"content": {"role": "model", "parts": parts}, "finishReason": "STOP"}],
        "usageMetadata": {"promptTokenCount": 1, "candidatesTokenCount": 1, "totalTokenCount": 2},
    });
    format!("data: {event}\n\n")
}

/// What a provider reads of one request for its cache: the settings that
/// pick a cache of their own, and the cached content in the order the
/// provider reads it, one labeled item per tool, system block and message.
pub(super) struct CachedRequest {
    pub(super) settings: Value,
    pub(super) items: Vec<(String, Value)>,
}

impl CachedRequest {
    pub(super) fn of(provider: Provider, url: &str, body: &Value) -> Self {
        let mut items = Vec::new();
        let mut section = |name: &str, value: &Value| {
            let entries = match value {
                Value::Null => Vec::new(),
                Value::Array(entries) => entries.clone(),
                other => vec![other.clone()],
            };
            for (index, entry) in entries.into_iter().enumerate() {
                items.push((format!("{name}[{index}]"), entry));
            }
        };
        let settings = match provider {
            // Where a cache breakpoint sits is not part of what is cached.
            Provider::Anthropic => {
                let mut body = body.clone();
                strip_cache_control(&mut body);
                section("tools", &body["tools"]);
                section("system", &body["system"]);
                section("messages", &body["messages"]);
                json!([
                    body["model"],
                    body["thinking"],
                    body["output_config"],
                    body["speed"]
                ])
            }
            Provider::Responses => {
                section("tools", &body["tools"]);
                section("instructions", &body["instructions"]);
                section("input", &body["input"]);
                json!([body["model"], body["service_tier"], body["reasoning"]])
            }
            Provider::ChatCompletions => {
                section("tools", &body["tools"]);
                section("messages", &body["messages"]);
                json!([
                    body["model"],
                    body["service_tier"],
                    body["reasoning_effort"]
                ])
            }
            // The model is in the URL; tools come as one declarations list.
            Provider::Gemini => {
                let declarations: Vec<Value> = body["tools"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .flat_map(|tool| tool["functionDeclarations"].as_array().cloned())
                    .flatten()
                    .collect();
                section("tools", &Value::Array(declarations));
                section("systemInstruction", &body["systemInstruction"]);
                section("contents", &body["contents"]);
                let model = url.split('?').next().unwrap_or(url);
                json!([model, body["generationConfig"]["thinkingConfig"]])
            }
        };
        Self { settings, items }
    }

    /// Items in the tools and system sections.
    pub(super) fn standing(&self) -> Vec<&(String, Value)> {
        self.items
            .iter()
            .filter(|(label, _)| {
                ["tools[", "system[", "instructions[", "systemInstruction["]
                    .iter()
                    .any(|section| label.starts_with(section))
            })
            .collect()
    }
}

fn strip_cache_control(value: &mut Value) {
    match value {
        Value::Object(object) => {
            object.remove("cache_control");
            object.values_mut().for_each(strip_cache_control);
        }
        Value::Array(entries) => entries.iter_mut().for_each(strip_cache_control),
        _ => {}
    }
}
