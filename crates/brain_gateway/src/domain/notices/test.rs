use serde_json::json;

use super::*;

fn frames() -> Vec<String> {
    vec![
        "<macro-runtime-notice>{\"id\":1}</macro-runtime-notice>".to_owned(),
        "<macro-runtime-notice>{\"id\":2}</macro-runtime-notice>".to_owned(),
    ]
}

fn object(value: serde_json::Value) -> Map<String, Value> {
    match value {
        Value::Object(object) => object,
        _ => panic!("not an object"),
    }
}

#[test]
fn responses_notices_follow_the_tool_results_as_one_user_message() {
    let mut body = object(json!({
        "input": [
            { "role": "user", "content": "check the build" },
            { "type": "function_call", "call_id": "c1", "name": "bash", "arguments": "{}" },
            { "type": "function_call_output", "call_id": "c1", "output": "ok" },
        ],
    }));
    assert!(insert(Operation::Responses, &mut body, &frames()));
    assert_eq!(
        Value::Object(body),
        json!({
            "input": [
                { "role": "user", "content": "check the build" },
                { "type": "function_call", "call_id": "c1", "name": "bash", "arguments": "{}" },
                { "type": "function_call_output", "call_id": "c1", "output": "ok" },
                {
                    "type": "message",
                    "role": "user",
                    "content": [
                        { "type": "input_text", "text": "<macro-runtime-notice>{\"id\":1}</macro-runtime-notice>" },
                        { "type": "input_text", "text": "<macro-runtime-notice>{\"id\":2}</macro-runtime-notice>" },
                    ],
                },
            ],
        })
    );
}

#[test]
fn a_string_input_becomes_the_first_user_message() {
    let mut body = object(json!({ "input": "hello" }));
    assert!(insert(Operation::Responses, &mut body, &frames()[..1]));
    assert_eq!(
        Value::Object(body),
        json!({
            "input": [
                { "role": "user", "content": "hello" },
                {
                    "type": "message",
                    "role": "user",
                    "content": [
                        { "type": "input_text", "text": "<macro-runtime-notice>{\"id\":1}</macro-runtime-notice>" },
                    ],
                },
            ],
        })
    );
}

#[test]
fn a_body_with_no_input_goes_as_it_came() {
    for body in [
        json!({}),
        json!({ "input": [] }),
        json!({ "input": 7 }),
        json!({ "input": [
            { "role": "user", "content": "hi" },
            { "type": "compaction_trigger" },
        ] }),
    ] {
        let mut changed = object(body.clone());
        assert!(!insert(Operation::Responses, &mut changed, &frames()));
        assert_eq!(Value::Object(changed), body);
    }
}

#[test]
fn no_frames_change_nothing() {
    let mut body = object(json!({ "input": "hello" }));
    assert!(!insert(Operation::Responses, &mut body, &[]));
    assert_eq!(Value::Object(body), json!({ "input": "hello" }));
}

#[test]
fn gemini_notices_join_the_users_last_turn_after_its_function_responses() {
    let mut body = object(json!({
        "contents": [
            { "role": "model", "parts": [{ "functionCall": { "name": "bash" }, "thoughtSignature": "c2ln" }] },
            { "role": "user", "parts": [{ "functionResponse": { "name": "bash", "response": {} } }] },
        ],
    }));
    assert!(insert(
        Operation::StreamGenerateContent,
        &mut body,
        &frames()
    ));
    assert_eq!(
        body["contents"][1]["parts"],
        json!([
            { "functionResponse": { "name": "bash", "response": {} } },
            { "text": "<macro-runtime-notice>{\"id\":1}</macro-runtime-notice>" },
            { "text": "<macro-runtime-notice>{\"id\":2}</macro-runtime-notice>" },
        ])
    );
    assert_eq!(
        body["contents"][0],
        json!({ "role": "model", "parts": [{ "functionCall": { "name": "bash" }, "thoughtSignature": "c2ln" }] })
    );
}

#[test]
fn gemini_notices_after_a_model_turn_are_a_new_user_turn() {
    let mut body = object(json!({
        "contents": [{ "role": "model", "parts": [{ "text": "done" }] }],
    }));
    assert!(insert(
        Operation::GenerateContent,
        &mut body,
        &frames()[..1]
    ));
    assert_eq!(
        body["contents"][1],
        json!({
            "role": "user",
            "parts": [{ "text": "<macro-runtime-notice>{\"id\":1}</macro-runtime-notice>" }],
        })
    );
}

#[test]
fn a_gemini_body_with_no_contents_goes_as_it_came() {
    for body in [json!({}), json!({ "contents": [] })] {
        let mut changed = object(body.clone());
        assert!(!insert(Operation::GenerateContent, &mut changed, &frames()));
        assert_eq!(Value::Object(changed), body);
    }
}
