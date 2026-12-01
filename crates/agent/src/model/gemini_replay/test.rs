use super::*;
use crate::{GEMINI_4_CARBON, GEMINI_4_NEON};

const HYDROGEN: &str = "google/gemini-4-hydrogen";

fn started(model: &str, history: Vec<GeminiReplay>) -> (GeminiReplaySession, GeminiReplayStart) {
    let session = GeminiReplaySession::new(history);
    let start = session.start(model);
    (session, start)
}

fn saved(model: &str, parts: &Value) -> GeminiReplay {
    let (response, _) = capture_parts(parts.as_array().unwrap()).unwrap();
    GeminiReplay {
        model: model.into(),
        responses: vec![response],
    }
}

fn signed_parts() -> Value {
    json!([
        {"text": "One "},
        {"text": "item", "thoughtSignature": "dGV4dA=="},
        {"text": "", "thoughtSignature": "ZW1wdHk="},
        {"functionCall": {"id":"call-a_", "name":"lookup", "args":{"name":"private-demo"}},
         "thoughtSignature":"Y2FsbA=="},
        {"functionCall": {"id":"call-b", "name":"lookup", "args":{"name":"other"}}}
    ])
}

/// The request body Rig builds for a history holding `signed_parts`.
fn request() -> Value {
    let first = call_alias("call-a_");
    let second = call_alias("call-b");
    json!({"contents":[
        {"role":"user","parts":[{"text":"find items"}]},
        {"role":"model","parts":[
            {"text":"One item"},
            {"functionCall":{"name":"lookup","id":first,"args":{"name":"private-demo"}}},
            {"functionCall":{"id":second,"name":"lookup","args":{"name":"other"}}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":first,"name":"lookup","response":{"result":"a"}}},
            {"functionResponse":{"id":second,"name":"lookup","response":{"result":"b"}}}
        ]},
        {"role":"user","parts":[{"text":"continue"}]}
    ]})
}

#[test]
fn every_gemini_model_cold_replays_exact_boundaries_and_keeps_content_out_of_metadata() {
    for model in [HYDROGEN, GEMINI_4_NEON, GEMINI_4_CARBON] {
        let parts = signed_parts();
        let text = serde_json::to_string(&saved(model, &parts)).unwrap();
        assert!(!text.contains("private-demo"));
        assert!(!text.contains("One "));
        let (resumed, start) = started(model, vec![serde_json::from_str(&text).unwrap()]);
        assert_eq!(start.signed_turns, 1);

        let mut body = request();
        let applied = resumed.apply(&mut body);
        assert_eq!(
            applied,
            GeminiReplayApplied {
                restored: 1,
                unsigned: 0
            }
        );
        assert_eq!(body["contents"][1]["parts"], parts, "{model}");
        let results = &body["contents"][2]["parts"];
        assert_eq!(results[0]["functionResponse"]["id"], "call-a_");
        assert_eq!(results[1]["functionResponse"]["id"], "call-b");
    }
}

#[test]
fn history_from_another_model_replays_unsigned() {
    let (resumed, start) = started(HYDROGEN, vec![saved(GEMINI_4_NEON, &signed_parts())]);
    assert_eq!(
        start,
        GeminiReplayStart {
            signed_turns: 0,
            other_model_turns: 1,
            over_budget_turns: 0
        }
    );
    let mut body = request();
    let sent = body.clone();
    assert_eq!(resumed.apply(&mut body).unsigned, 1);
    assert_eq!(body, sent);
}

#[test]
fn stale_or_mismatched_state_leaves_the_request_unsigned() {
    let (resumed, _) = started(HYDROGEN, vec![saved(HYDROGEN, &signed_parts())]);
    let mut body = request();
    body["contents"][1]["parts"][0]["text"] = json!("Two items");
    let sent = body.clone();
    let applied = resumed.apply(&mut body);
    assert_eq!(applied.restored, 0);
    assert_eq!(applied.unsigned, 1);
    assert_eq!(body, sent);
}

#[test]
fn unsigned_turns_before_signed_ones_do_not_shift_their_state() {
    // A turn from before replay state existed, then a signed one.
    let (resumed, _) = started(HYDROGEN, vec![saved(HYDROGEN, &signed_parts())]);
    let mut body = request();
    let contents = body["contents"].as_array_mut().unwrap();
    contents.splice(
        1..1,
        [
            json!({"role":"model","parts":[{"text":"An older answer"}]}),
            json!({"role":"user","parts":[{"text":"and then"}]}),
        ],
    );
    let applied = resumed.apply(&mut body);
    assert_eq!(
        applied,
        GeminiReplayApplied {
            restored: 1,
            unsigned: 1
        }
    );
    assert_eq!(body["contents"][1]["parts"][0]["text"], "An older answer");
    assert_eq!(body["contents"][3]["parts"], signed_parts());
}

#[test]
fn the_session_budget_keeps_the_newest_turns() {
    let big = "x".repeat(MAX_GEMINI_SESSION_REPLAY_BYTES / 2);
    let turn = |text: &str| saved(HYDROGEN, &json!([{"text": text, "thoughtSignature": big}]));
    let (_, start) = started(HYDROGEN, vec![turn("old"), turn("middle"), turn("new")]);
    assert_eq!(start.signed_turns, 1);
    assert_eq!(start.over_budget_turns, 2);
}

#[test]
fn signatures_may_sit_on_any_call_and_calls_may_lack_ids() {
    let parts = json!([
        {"functionCall": {"name":"lookup", "args":{"name":"a"}}, "thoughtSignature":"YQ=="},
        {"functionCall": {"id":"call-b", "name":"lookup", "args":{"name":"b"}},
         "thoughtSignature":"Yg=="}
    ]);
    let (session, _) = started(HYDROGEN, vec![]);
    let mut capture = Capture::new(session.clone());
    capture.event(&json!({"candidates":[{
        "finishReason":"STOP",
        "content":{"role":"model","parts":parts}
    }]}));
    assert!(!session.blocks_tool_call(None, "lookup", r#"{"name":"a"}"#));
    assert!(!session.blocks_tool_call(Some(&call_alias("call-b")), "lookup", r#"{"name":"b"}"#));
    assert!(session.blocks_tool_call(Some(&call_alias("call-b")), "lookup", r#"{"name":"c"}"#));

    // Rig replays the ID-less call under its own correlation ID.
    let mut body = json!({"contents":[
        {"role":"user","parts":[{"text":"look"}]},
        {"role":"model","parts":[
            {"functionCall":{"id":"rig-1","name":"lookup","args":{"name":"a"}}},
            {"functionCall":{"id":call_alias("call-b"),"name":"lookup","args":{"name":"b"}}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":"rig-1","name":"lookup","response":{}}},
            {"functionResponse":{"id":call_alias("call-b"),"name":"lookup","response":{}}}
        ]}
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(body["contents"][1]["parts"], parts);
    assert!(
        body["contents"][2]["parts"][0]["functionResponse"]
            .get("id")
            .is_none()
    );
    assert_eq!(
        body["contents"][2]["parts"][1]["functionResponse"]["id"],
        "call-b"
    );
    assert!(session.complete().is_some());
}

#[test]
fn a_response_that_loses_its_signatures_blocks_its_tools() {
    let (session, _) = started(HYDROGEN, vec![]);
    let mut capture = Capture::new(session.clone());
    capture.event(&json!({"candidates":[{"content":{"parts":[
        {"functionCall":{"id":"call-a","name":"lookup","args":{}},"thoughtSignature":"YQ=="}
    ]}}]}));
    capture.invalidate();
    capture.event(&json!({"candidates":[{"finishReason":"STOP"}]}));
    assert!(session.blocks_tool_call(Some(&call_alias("call-a")), "lookup", "{}"));
    assert!(session.complete().is_none());

    // The next response starts clean.
    let _next = Capture::new(session.clone());
    assert!(!session.blocks_tool_call(Some(&call_alias("call-a")), "lookup", "{}"));
}

#[test]
fn a_turn_too_large_to_persist_still_replays_within_the_turn() {
    let (session, _) = started(HYDROGEN, vec![]);
    let big = "x".repeat(MAX_GEMINI_TURN_REPLAY_BYTES);
    let mut capture = Capture::new(session.clone());
    capture.event(
        &json!({"candidates":[{"finishReason":"STOP","content":{"parts":[
            {"text":"answer","thoughtSignature":big}
        ]}}]}),
    );
    let mut body = json!({"contents":[
        {"role":"user","parts":[{"text":"ask"}]},
        {"role":"model","parts":[{"text":"answer"}]}
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(
        body["contents"][1]["parts"][0]["thoughtSignature"],
        json!(big)
    );
    assert!(session.complete().is_none());
}

#[test]
fn only_gemini_models_take_the_replay_path() {
    for model in [
        HYDROGEN,
        GEMINI_4_NEON,
        GEMINI_4_CARBON,
        "google/gemini-5-future",
    ] {
        assert!(is_gemini_model(model), "{model}");
    }
    for model in [
        "anthropic/claude-opus-5-5",
        "google/imagen-4",
        "gemini-4-hydrogen",
    ] {
        assert!(!is_gemini_model(model), "{model}");
    }
}
