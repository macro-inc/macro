use serde_json::json;

use super::*;
use crate::rejection::RejectionKind;

fn every_model(_: BrainModel) -> bool {
    true
}

fn openai(body: serde_json::Value) -> Result<Checked, Rejection> {
    check(
        &Target::OpenaiResponses,
        &serde_json::to_vec(&body).unwrap(),
        every_model,
    )
}

#[test]
fn an_openai_request_runs_on_the_default_tier_and_is_never_stored() {
    let checked = openai(json!({
        "model": "gpt-6.2-sol",
        "input": [{"role": "developer", "content": "be brief"}],
        "tools": [{"type": "function", "name": "bash", "parameters": {}}],
        "service_tier": "auto",
        "store": true,
        "stream": true,
        "prompt_cache_key": "agent-1",
    }))
    .unwrap();

    assert_eq!(checked.model, BrainModel::Gpt62Sol);
    assert_eq!(checked.operation, Operation::Responses);
    assert!(checked.streaming);
    assert_eq!(
        serde_json::Value::Object(checked.body),
        json!({
            "model": "gpt-6.2-sol",
            "input": [{"role": "developer", "content": "be brief"}],
            "tools": [{"type": "function", "name": "bash", "parameters": {}}],
            "service_tier": "default",
            "store": false,
            "stream": true,
            "prompt_cache_key": "agent-1",
        })
    );
}

#[test]
fn an_openai_model_off_the_list_is_refused_with_the_list() {
    let refused = openai(json!({ "model": "gpt-4o", "input": "hi" })).unwrap_err();
    assert_eq!(refused.kind, RejectionKind::ModelNotAllowed);
    assert_eq!(
        refused.message,
        "model `gpt-4o` is not available on Macro credits; use one of: gpt-6.3-astra, gpt-6-astra, gpt-6.2-sol, gpt-6.1-terra, gpt-6-luna"
    );

    let unserved = check(
        &Target::OpenaiResponses,
        br#"{"model":"gpt-6-astra","input":"hi"}"#,
        |model| model == BrainModel::Gpt6Luna,
    )
    .unwrap_err();
    assert_eq!(unserved.kind, RejectionKind::ModelNotAllowed);
    assert_eq!(
        unserved.message,
        "model `gpt-6-astra` is not available on Macro credits; use one of: gpt-6-luna"
    );
}

#[test]
fn openai_fields_that_spend_off_the_meter_or_reach_stored_state_are_refused() {
    for body in [
        json!({ "model": "gpt-6-luna", "input": "hi", "background": true }),
        json!({ "model": "gpt-6-luna", "input": "hi", "previous_response_id": "resp_1" }),
        json!({ "model": "gpt-6-luna", "input": "hi", "conversation": "conv_1" }),
        json!({ "model": "gpt-6-luna", "input": "hi", "prompt": { "id": "pmpt_1" } }),
        json!({ "model": "gpt-6-luna", "input": "hi", "tools": [{ "type": "web_search" }] }),
        json!({ "model": "gpt-6-luna", "input": "hi", "tools": [{ "name": "untyped" }] }),
        json!({ "model": "gpt-6-luna", "input": "hi", "tools": {} }),
        json!({ "model": "gpt-6-luna", "input": "hi", "service_tier": "priority" }),
        json!({ "model": "gpt-6-luna", "input": "hi", "service_tier": "flex" }),
        json!({ "model": "gpt-6-luna", "input": "hi", "stream": "yes" }),
        json!({ "input": "hi" }),
    ] {
        let refused = openai(body.clone()).unwrap_err();
        assert_eq!(refused.kind, RejectionKind::InvalidRequest, "{body}");
    }
}

#[test]
fn openai_input_items_that_reach_stored_state_are_refused() {
    for input in [
        json!([{ "type": "item_reference", "id": "msg_1" }]),
        json!([{ "id": "msg_1" }]),
        json!([{ "type": null, "id": "msg_1" }]),
        json!([{ "type": "additional_tools", "tools": [{ "type": "file_search" }] }]),
        json!([{ "type": "additional_tools", "tools": [{ "type": "computer_use" }] }]),
        json!([{ "type": "reasoning", "id": "rs_1", "summary": [] }]),
        json!([{ "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "" }]),
        json!([{ "role": "user", "content": [{ "type": "input_file", "file_id": "file-1" }] }]),
        json!([{ "role": "user", "content": [{ "type": "input_image", "file_id": "file-1" }] }]),
        json!([{
            "type": "function_call_output",
            "call_id": "c1",
            "output": [{ "type": "input_image", "file_id": "file-1" }],
        }]),
    ] {
        let refused = openai(json!({ "model": "gpt-6-luna", "input": input.clone() })).unwrap_err();
        assert_eq!(refused.kind, RejectionKind::InvalidRequest, "{input}");
    }
}

#[test]
fn openai_input_items_carried_whole_pass() {
    let input = json!([
        { "role": "developer", "content": "be brief" },
        { "role": "user", "content": [{ "type": "input_text", "text": "hi" }, { "type": "input_image", "image_url": "data:image/png;base64,AAAA" }] },
        { "type": "reasoning", "id": "rs_1", "summary": [], "encrypted_content": "gAAAA" },
        { "type": "function_call", "call_id": "c1", "name": "bash", "arguments": "{\"file_id\":\"in a string\"}" },
        { "type": "function_call_output", "call_id": "c1", "output": "ok" },
        { "type": "additional_tools", "tools": [{ "type": "function", "name": "grep", "parameters": {} }] },
    ]);
    let checked = openai(json!({ "model": "gpt-6-luna", "input": input.clone() })).unwrap();
    assert_eq!(checked.body["input"], input);
}

#[test]
fn openai_fields_set_to_their_off_value_pass() {
    let checked = openai(json!({
        "model": "gpt-6-luna",
        "input": "hi",
        "background": false,
        "previous_response_id": null,
        "service_tier": null,
        "tools": null,
    }))
    .unwrap();
    assert!(!checked.streaming);
    assert!(!offers_tools(&checked.body));
}

#[test]
fn a_body_that_is_not_a_json_object_is_refused() {
    for body in [&b"[]"[..], b"not json", b"\"text\""] {
        let refused = check(&Target::OpenaiResponses, body, every_model).unwrap_err();
        assert_eq!(refused.kind, RejectionKind::InvalidRequest);
    }
}

fn gemini(call: &str, query: Option<&str>, body: serde_json::Value) -> Result<Checked, Rejection> {
    check(
        &Target::Google {
            call: call.to_owned(),
            query: query.map(str::to_owned),
        },
        &serde_json::to_vec(&body).unwrap(),
        every_model,
    )
}

#[test]
fn a_gemini_request_goes_as_it_came() {
    let body = json!({
        "contents": [{ "role": "user", "parts": [{ "text": "hi", "thoughtSignature": "c2ln" }] }],
        "tools": [{ "functionDeclarations": [{ "name": "bash" }] }],
        "generationConfig": { "candidateCount": 1, "thinkingConfig": { "includeThoughts": true } },
    });
    let checked = gemini(
        "gemini-4-hydrogen:streamGenerateContent",
        Some("alt=sse"),
        body.clone(),
    )
    .unwrap();
    assert_eq!(checked.model, BrainModel::Gemini4Hydrogen);
    assert_eq!(checked.operation, Operation::StreamGenerateContent);
    assert!(checked.streaming);
    assert_eq!(serde_json::Value::Object(checked.body), body);

    let whole = gemini(
        "gemini-4-neon:generateContent",
        None,
        json!({ "contents": [] }),
    )
    .unwrap();
    assert_eq!(whole.operation, Operation::GenerateContent);
    assert!(!whole.streaming);
}

#[test]
fn gemini_requests_that_spend_off_the_meter_or_carry_a_key_are_refused() {
    for (call, query, body) in [
        ("gemini-4-neon:streamGenerateContent", None, json!({})),
        (
            "gemini-4-neon:streamGenerateContent",
            Some("alt=sse&key=k"),
            json!({}),
        ),
        ("gemini-4-neon:generateContent", Some("key=k"), json!({})),
        ("gemini-4-neon:generateContent", Some("alt=sse"), json!({})),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "cachedContent": "cachedContents/1" }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "tools": [{ "googleSearch": {} }] }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "tools": [{ "functionDeclarations": [], "codeExecution": {} }] }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "generationConfig": { "candidateCount": 2 } }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "cached_content": "cachedContents/1" }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "generation_config": { "candidate_count": 4 } }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "generationConfig": { "thinkingConfig": { "includeThoughts": true } } }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "generation_config": { "thinking_config": { "include_thoughts": true } } }),
        ),
        (
            "gemini-4-hydrogen:generateContent",
            None,
            json!({ "contents": [{ "role": "user", "parts": [{ "fileData": { "fileUri": "files/1" } }] }] }),
        ),
        (
            "gemini-4-neon:generateContent",
            None,
            json!({ "contents": [{ "role": "user", "parts": [{ "inline_data": { "mime_type": "audio/wav", "data": "AA" } }] }] }),
        ),
        (
            "gemini-4-hydrogen:generateContent",
            None,
            json!({ "contents": [{ "role": "user", "parts": [{ "inline_data": { "mime_type": "video/mp4", "data": "AA" } }] }] }),
        ),
        (
            "gemini-4-hydrogen:generateContent",
            None,
            json!({ "contents": [{ "role": "user", "parts": [{ "inlineData": { "data": "AA" } }] }] }),
        ),
    ] {
        let refused = gemini(call, query, body.clone()).unwrap_err();
        assert_eq!(
            refused.kind,
            RejectionKind::InvalidRequest,
            "{call} {query:?} {body}"
        );
    }
}

#[test]
fn gemini_paths_and_models_off_the_list_are_refused() {
    let unknown = gemini("gemini-4-neon:countTokens", None, json!({})).unwrap_err();
    assert_eq!(unknown.kind, RejectionKind::UnsupportedEndpoint);
    let carbon = gemini("gemini-4-carbon:generateContent", None, json!({})).unwrap_err();
    assert_eq!(carbon.kind, RejectionKind::ModelNotAllowed);
    assert_eq!(
        carbon.message,
        "model `gemini-4-carbon` is not available on Macro credits; use one of: gemini-4-hydrogen, gemini-4-neon"
    );
}

#[test]
fn hydrogen_may_show_its_thoughts_and_any_model_may_see_an_image() {
    let body = json!({
        "contents": [{ "role": "user", "parts": [
            { "text": "what is this?" },
            { "inlineData": { "mimeType": "image/png", "data": "AA" } },
        ] }],
        "generationConfig": { "thinkingConfig": { "includeThoughts": true } },
    });
    gemini("gemini-4-hydrogen:generateContent", None, body.clone()).unwrap();
    let neon = json!({ "contents": body["contents"].clone() });
    gemini("gemini-4-neon:generateContent", None, neon).unwrap();
}

#[test]
fn hydrogen_may_hear_audio_because_it_bills_audio_as_text() {
    let body = json!({
        "contents": [{ "role": "user", "parts": [
            { "text": "what sounds are in this?" },
            { "inline_data": { "mime_type": "audio/wav", "data": "AA" } },
        ] }],
    });
    gemini("gemini-4-hydrogen:generateContent", None, body).unwrap();
}
