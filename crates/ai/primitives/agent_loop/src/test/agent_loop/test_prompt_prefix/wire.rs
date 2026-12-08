//! The prompt-prefix suite's wire side: each provider's scripted responses,
//! and what each provider caches of a request.

use super::Provider;
use crate::test::agent_loop::util::sse;
use serde_json::{Map, Value, json};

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

/// What a provider reads of one request for its cache: every setting outside
/// the cached content (any of which can pick a cache of its own), and the
/// cached content in the order the provider reads it, as canonicalized decoded
/// JSON items (not raw unparsed transport bytes; raw transport formatting such
/// as equivalent JSON string escapes and provider tokenization are outside
/// decoded-JSON inspection, while production telemetry observes actual cache
/// outcomes).
pub(super) struct CachedRequest {
    provider: Provider,
    pub(super) settings: Value,
    pub(super) items: Vec<(String, String)>,
    /// Leading `items` that belong to standing content (tools and system /
    /// developer preamble); everything after is the conversation.
    standing_len: usize,
}

impl CachedRequest {
    pub(super) fn of(provider: Provider, path: &str, body: &Value) -> Self {
        let mut settings = body.clone();
        let object = settings.as_object_mut().unwrap();
        let mut items = Vec::new();
        let standing_len = match provider {
            Provider::Anthropic => {
                // Where a cache breakpoint sits is not part of what is cached.
                strip_anthropic_breakpoints(object);
                push_section(&mut items, "tools", object.remove("tools"));
                push_section(&mut items, "system", object.remove("system"));
                let standing_len = items.len();
                push_section(&mut items, "messages", object.remove("messages"));
                standing_len
            }
            Provider::Responses => {
                // Some models bill `instructions` uncached on every call.
                assert!(body.get("instructions").is_none(), "{body}");
                push_section(&mut items, "tools", object.remove("tools"));
                push_prefixed_conversation(&mut items, "input", object.remove("input"))
            }
            Provider::ChatCompletions => {
                push_section(&mut items, "tools", object.remove("tools"));
                push_prefixed_conversation(&mut items, "messages", object.remove("messages"))
            }
            Provider::Gemini => {
                push_section(&mut items, "tools", object.remove("tools"));
                push_section(
                    &mut items,
                    "systemInstruction",
                    object.remove("systemInstruction"),
                );
                let standing_len = items.len();
                push_section(&mut items, "contents", object.remove("contents"));
                standing_len
            }
        };
        // Gemini names the model in the path.
        settings["path"] = json!(path);
        Self {
            provider,
            settings,
            items,
            standing_len,
        }
    }

    /// Items in the tools and system/developer preamble sections.
    pub(super) fn standing(&self) -> &[(String, String)] {
        &self.items[..self.standing_len]
    }

    /// Items in the conversation after the standing preamble.
    pub(super) fn conversation(&self) -> &[(String, String)] {
        &self.items[self.standing_len..]
    }

    /// Role and concatenated text of conversation item `index`, for verifying
    /// compacted notice and summary entries on the wire.
    pub(super) fn conversation_entry(&self, index: usize) -> Option<(String, String)> {
        let (_, raw) = self.conversation().get(index)?;
        let value: Value = serde_json::from_str(raw).ok()?;
        let role = value.get("role")?.as_str()?.to_owned();
        let text = match value.get("content").or_else(|| value.get("parts"))? {
            Value::String(text) => text.clone(),
            Value::Array(blocks) => blocks
                .iter()
                .filter_map(|block| block.get("text").and_then(Value::as_str))
                .collect::<String>(),
            _ => return None,
        };
        Some((role, text))
    }

    /// The wire field that identifies the model on this provider.
    pub(super) fn model_setting(&self) -> Value {
        match self.provider {
            Provider::Anthropic | Provider::Responses | Provider::ChatCompletions => {
                self.settings["model"].clone()
            }
            Provider::Gemini => self.settings["path"].clone(),
        }
    }

    /// The wire leaf field(s) that configure reasoning / thinking effort.
    pub(super) fn effort_setting(&self) -> Value {
        match self.provider {
            Provider::Anthropic => json!([
                self.settings.pointer("/output_config/effort"),
                self.settings.pointer("/thinking/budget_tokens"),
            ]),
            Provider::Responses => self
                .settings
                .pointer("/reasoning/effort")
                .cloned()
                .unwrap_or(Value::Null),
            Provider::ChatCompletions => self.settings["reasoning_effort"].clone(),
            Provider::Gemini => json!([
                self.settings
                    .pointer("/generationConfig/thinkingConfig/thinkingLevel"),
                self.settings
                    .pointer("/generationConfig/thinkingConfig/thinkingBudget"),
            ]),
        }
    }

    /// All settings except the provider's effort leaf field(s), keeping
    /// sibling fields (such as `reasoning.summary`, `output_config.*`, and
    /// `thinking.display`) in the unrelated-settings comparison.
    pub(super) fn settings_without_effort(&self) -> Value {
        let mut stripped = self.settings.clone();
        match self.provider {
            Provider::Anthropic => {
                remove_leaf_and_prune_empty(&mut stripped, "output_config", "effort");
                remove_leaf_and_prune_empty(&mut stripped, "thinking", "budget_tokens");
            }
            Provider::Responses => {
                remove_leaf_and_prune_empty(&mut stripped, "reasoning", "effort");
            }
            Provider::ChatCompletions => {
                stripped.as_object_mut().unwrap().remove("reasoning_effort");
            }
            Provider::Gemini => {
                if let Some(config) = stripped
                    .get_mut("generationConfig")
                    .and_then(Value::as_object_mut)
                {
                    if let Some(thinking) = config
                        .get_mut("thinkingConfig")
                        .and_then(Value::as_object_mut)
                    {
                        thinking.remove("thinkingLevel");
                        thinking.remove("thinkingBudget");
                        if thinking.is_empty() {
                            config.remove("thinkingConfig");
                        }
                    }
                    if config.is_empty() {
                        stripped.as_object_mut().unwrap().remove("generationConfig");
                    }
                }
            }
        }
        stripped
    }

    /// The wire field that configures the service tier or inference speed.
    pub(super) fn tier_setting(&self) -> Value {
        match self.provider {
            Provider::Anthropic => self.settings["speed"].clone(),
            Provider::Responses | Provider::ChatCompletions => {
                self.settings["service_tier"].clone()
            }
            Provider::Gemini => Value::Null,
        }
    }

    /// All settings except the provider's tier / speed field.
    pub(super) fn settings_without_tier(&self) -> Value {
        let mut stripped = self.settings.clone();
        match self.provider {
            Provider::Anthropic => {
                stripped.as_object_mut().unwrap().remove("speed");
            }
            Provider::Responses | Provider::ChatCompletions => {
                stripped.as_object_mut().unwrap().remove("service_tier");
            }
            Provider::Gemini => {}
        }
        stripped
    }
}

/// Remove `leaf` from object `parent` inside `settings`, pruning `parent` if
/// it becomes empty so sibling fields remain comparable while an effort-only
/// container compares equal to an absent one.
fn remove_leaf_and_prune_empty(settings: &mut Value, parent: &str, leaf: &str) {
    let Some(root) = settings.as_object_mut() else {
        return;
    };
    let empty = root
        .get_mut(parent)
        .and_then(Value::as_object_mut)
        .is_some_and(|object| {
            object.remove(leaf);
            object.is_empty()
        });
    if empty {
        root.remove(parent);
    }
}

/// Push a section's items, distinguishing an array (`name[i]`) from a
/// singleton value (`name`).
fn push_section(items: &mut Vec<(String, String)>, name: &str, value: Option<Value>) {
    match value {
        None => {}
        Some(Value::Array(entries)) => {
            for (index, entry) in entries.iter().enumerate() {
                items.push((format!("{name}[{index}]"), entry.to_string()));
            }
        }
        Some(other) => items.push((name.to_owned(), other.to_string())),
    }
}

/// Push a conversation array whose leading `system`/`developer` items form
/// the standing system prompt, returning the index where conversation starts.
fn push_prefixed_conversation(
    items: &mut Vec<(String, String)>,
    name: &str,
    value: Option<Value>,
) -> usize {
    match value {
        None => items.len(),
        Some(Value::Array(entries)) => {
            let mut leading = true;
            let mut standing_len = items.len();
            for (index, entry) in entries.iter().enumerate() {
                let role = entry.get("role").and_then(Value::as_str);
                leading = leading && matches!(role, Some("system" | "developer"));
                items.push((format!("{name}[{index}]"), entry.to_string()));
                if leading {
                    standing_len = items.len();
                }
            }
            standing_len
        }
        Some(other) => {
            let is_system = matches!(
                other.get("role").and_then(Value::as_str),
                Some("system" | "developer")
            );
            items.push((name.to_owned(), other.to_string()));
            if is_system {
                items.len()
            } else {
                items.len() - 1
            }
        }
    }
}

/// Strip Anthropic `cache_control` markers only at protocol breakpoint
/// positions (top level, `tools[i]`, `system[i]`, `messages[i].content[j]`),
/// leaving any nested `cache_control` key inside tool schemas or tool inputs
/// intact.
fn strip_anthropic_breakpoints(body: &mut Map<String, Value>) {
    body.remove("cache_control");
    for key in ["tools", "system"] {
        if let Some(Value::Array(blocks)) = body.get_mut(key) {
            for block in blocks {
                if let Value::Object(object) = block {
                    object.remove("cache_control");
                }
            }
        }
    }
    if let Some(Value::Array(messages)) = body.get_mut("messages") {
        for message in messages {
            if let Some(Value::Array(content)) = message.get_mut("content") {
                for block in content {
                    if let Value::Object(object) = block {
                        object.remove("cache_control");
                    }
                }
            }
        }
    }
}

#[test]
fn anthropic_breakpoint_stripping_keeps_nested_payload_keys() {
    let body = json!({
        "model": "claude-sonnet-5-5",
        "cache_control": {"type": "ephemeral"},
        "tools": [{
            "name": "Configure",
            "input_schema": {
                "type": "object",
                "properties": {"cache_control": {"type": "string"}}
            },
            "cache_control": {"type": "ephemeral"}
        }],
        "system": [{
            "type": "text",
            "text": "You are Macro.",
            "cache_control": {"type": "ephemeral"}
        }],
        "messages": [{
            "role": "assistant",
            "content": [{
                "type": "tool_use",
                "id": "call_1",
                "name": "Configure",
                "input": {"cache_control": "no-store"},
                "cache_control": {"type": "ephemeral"}
            }]
        }]
    });
    let cached = CachedRequest::of(Provider::Anthropic, "/v1/messages", &body);
    assert!(cached.settings.get("cache_control").is_none());
    assert!(!cached.items[0].1.contains("\"ephemeral\""));
    assert!(cached.items[0].1.contains("\"cache_control\""));
    assert!(!cached.items[1].1.contains("\"cache_control\""));
    assert!(!cached.items[2].1.contains("\"ephemeral\""));
    assert!(cached.items[2].1.contains("\"no-store\""));
}

#[test]
fn singleton_and_one_element_array_sections_produce_distinct_labels() {
    let singleton = CachedRequest::of(
        Provider::Anthropic,
        "/v1/messages",
        &json!({"model": "claude-sonnet-5-5", "system": "hello", "messages": []}),
    );
    let array = CachedRequest::of(
        Provider::Anthropic,
        "/v1/messages",
        &json!({"model": "claude-sonnet-5-5", "system": ["hello"], "messages": []}),
    );
    assert_eq!(singleton.items[0].0, "system");
    assert_eq!(array.items[0].0, "system[0]");
}

#[test]
fn effort_comparison_isolates_leaf_and_preserves_sibling_settings() {
    let responses_low = CachedRequest::of(
        Provider::Responses,
        "/v1/responses",
        &json!({"model": "gpt-6.2-sol", "reasoning": {"effort": "low", "summary": "auto"}, "input": []}),
    );
    let responses_summary_changed = CachedRequest::of(
        Provider::Responses,
        "/v1/responses",
        &json!({"model": "gpt-6.2-sol", "reasoning": {"effort": "low", "summary": "detailed"}, "input": []}),
    );
    assert_eq!(
        responses_low.effort_setting(),
        responses_summary_changed.effort_setting()
    );
    assert_ne!(
        responses_low.settings_without_effort(),
        responses_summary_changed.settings_without_effort()
    );

    let anthropic_low = CachedRequest::of(
        Provider::Anthropic,
        "/v1/messages",
        &json!({
            "model": "claude-sonnet-5-5",
            "thinking": {"type": "adaptive", "display": "summarized"},
            "output_config": {"effort": "low", "format": "json"},
            "messages": []
        }),
    );
    let anthropic_sibling_changed = CachedRequest::of(
        Provider::Anthropic,
        "/v1/messages",
        &json!({
            "model": "claude-sonnet-5-5",
            "thinking": {"type": "adaptive", "display": "omitted"},
            "output_config": {"effort": "high", "format": "json"},
            "messages": []
        }),
    );
    assert_ne!(
        anthropic_low.effort_setting(),
        anthropic_sibling_changed.effort_setting()
    );
    assert_ne!(
        anthropic_low.settings_without_effort(),
        anthropic_sibling_changed.settings_without_effort()
    );
}
