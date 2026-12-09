use super::*;
use crate::{GEMINI_4_CARBON, GEMINI_4_NEON};

const HYDROGEN: &str = "google/gemini-4-hydrogen";

/// A turn's state, started on `model`, with each earlier prompt's saved
/// turn, if any.
fn started(
    model: &str,
    history: Vec<Option<GeminiReplay>>,
) -> (GeminiReplaySession, GeminiReplayStart) {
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
        let (resumed, start) = started(model, vec![Some(serde_json::from_str(&text).unwrap())]);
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
    let (resumed, start) = started(HYDROGEN, vec![Some(saved(GEMINI_4_NEON, &signed_parts()))]);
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
    let (resumed, _) = started(HYDROGEN, vec![Some(saved(HYDROGEN, &signed_parts()))]);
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
    let (resumed, _) = started(HYDROGEN, vec![None, Some(saved(HYDROGEN, &signed_parts()))]);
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
    let (_, start) = started(
        HYDROGEN,
        vec![Some(turn("old")), Some(turn("middle")), Some(turn("new"))],
    );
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
    let (session, _) = started(HYDROGEN, Vec::new());
    let mut capture = Capture::new(session.clone());
    capture.event(&json!({"candidates":[{
        "finishReason":"STOP",
        "content":{"role":"model","parts":parts}
    }]}));
    assert!(!session.blocks_tool_call(None, "lookup", r#"{"name":"a"}"#));
    assert!(!session.blocks_tool_call(Some(&call_alias("call-b")), "lookup", r#"{"name":"b"}"#));
    assert!(session.blocks_tool_call(Some(&call_alias("call-b")), "lookup", r#"{"name":"c"}"#));

    // Within the turn, Rig sends the ID-less call and its result without IDs.
    let mut body = json!({"contents":[
        {"role":"user","parts":[{"text":"look"}]},
        {"role":"model","parts":[
            {"functionCall":{"name":"lookup","args":{"name":"a"}}},
            {"functionCall":{"id":call_alias("call-b"),"name":"lookup","args":{"name":"b"}}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":call_alias("call-b"),"name":"lookup","response":{"b":1}}},
            {"functionResponse":{"name":"lookup","response":{"a":1}}}
        ]}
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(body["contents"][1]["parts"], parts);
    let results = &body["contents"][2]["parts"];
    assert_eq!(results[0]["functionResponse"]["response"], json!({"a":1}));
    assert!(results[0]["functionResponse"].get("id").is_none());
    assert_eq!(results[1]["functionResponse"]["id"], "call-b");

    // On a cold reload Rig replays it under its own correlation ID.
    let saved = session.complete().unwrap();
    let (cold, _) = started(HYDROGEN, vec![Some(saved)]);
    let mut body = json!({"contents":[
        {"role":"user","parts":[{"text":"look"}]},
        {"role":"model","parts":[
            {"functionCall":{"id":"rig-1","name":"lookup","args":{"name":"a"}}},
            {"functionCall":{"id":call_alias("call-b"),"name":"lookup","args":{"name":"b"}}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":"rig-1","name":"lookup","response":{}}},
            {"functionResponse":{"id":call_alias("call-b"),"name":"lookup","response":{}}}
        ]},
        {"role":"user","parts":[{"text":"again"}]}
    ]});
    assert_eq!(cold.apply(&mut body).restored, 1);
    assert_eq!(body["contents"][1]["parts"], parts);
    assert!(
        body["contents"][2]["parts"][0]["functionResponse"]
            .get("id")
            .is_none()
    );
}

#[test]
fn a_response_that_loses_its_signatures_blocks_its_tools() {
    let (session, _) = started(HYDROGEN, Vec::new());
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
    let (session, _) = started(HYDROGEN, Vec::new());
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

#[test]
fn identical_content_in_an_unsigned_turn_never_takes_a_later_turns_signature() {
    // Turn one (no state) and turn two (signed) make the same call.
    let call = json!([
        {"functionCall": {"id":"call-2", "name":"search", "args":{"q":"foo"}},
         "thoughtSignature":"dHdv"}
    ]);
    let (session, _) = started(HYDROGEN, vec![None, Some(saved(HYDROGEN, &call))]);
    let alias = call_alias("call-2");
    let turn = |id: &str| {
        [
            json!({"role":"model","parts":[{"functionCall":{"id":id,"name":"search","args":{"q":"foo"}}}]}),
            json!({"role":"user","parts":[{"functionResponse":{"id":id,"name":"search","response":{}}}]}),
        ]
    };
    let mut contents = vec![json!({"role":"user","parts":[{"text":"one"}]})];
    contents.extend(turn("rig-1"));
    contents.push(json!({"role":"user","parts":[{"text":"two"}]}));
    contents.extend(turn(&alias));
    contents.push(json!({"role":"user","parts":[{"text":"three"}]}));
    let mut body = json!({ "contents": contents });
    let applied = session.apply(&mut body);
    assert_eq!(
        applied,
        GeminiReplayApplied {
            restored: 1,
            unsigned: 1
        }
    );
    assert!(
        body["contents"][1]["parts"][0]
            .get("thoughtSignature")
            .is_none()
    );
    assert_eq!(body["contents"][4]["parts"], call);

    // This turn repeats the call: its signature stays with this turn.
    let mut capture = Capture::new(session.clone());
    let current = json!([
        {"functionCall": {"id":"call-3", "name":"search", "args":{"q":"foo"}},
         "thoughtSignature":"dGhyZWU="}
    ]);
    capture.event(&json!({"candidates":[{"finishReason":"STOP","content":{"parts":current}}]}));
    let mut next = body.clone();
    let contents = next["contents"].as_array_mut().unwrap();
    contents.extend(turn(&call_alias("call-3")));
    // The earlier turns as Rig sends them again, unsigned.
    contents[1] = json!({"role":"model","parts":[{"functionCall":{"id":"rig-1","name":"search","args":{"q":"foo"}}}]});
    contents[4] = json!({"role":"model","parts":[{"functionCall":{"id":alias,"name":"search","args":{"q":"foo"}}}]});
    contents[5] = json!({"role":"user","parts":[{"functionResponse":{"id":alias,"name":"search","response":{}}}]});
    assert_eq!(session.apply(&mut next).restored, 2);
    assert!(
        next["contents"][1]["parts"][0]
            .get("thoughtSignature")
            .is_none()
    );
    assert_eq!(next["contents"][4]["parts"], call);
    assert_eq!(next["contents"][7]["parts"], current);
}

#[test]
fn repeated_text_replies_keep_their_own_signatures() {
    let done = |signature: &str| json!([{"text": "Done.", "thoughtSignature": signature}]);
    let (session, start) = started(
        HYDROGEN,
        vec![
            Some(saved(HYDROGEN, &done("b25l"))),
            None,
            Some(saved(HYDROGEN, &done("dGhyZWU="))),
        ],
    );
    assert_eq!(start.signed_turns, 2);
    let mut contents = Vec::new();
    for prompt in ["one", "two", "three"] {
        contents.push(json!({"role":"user","parts":[{"text":prompt}]}));
        contents.push(json!({"role":"model","parts":[{"text":"Done."}]}));
    }
    contents.push(json!({"role":"user","parts":[{"text":"four"}]}));
    let mut body = json!({ "contents": contents });
    assert_eq!(session.apply(&mut body).restored, 2);
    assert_eq!(body["contents"][1]["parts"], done("b25l"));
    assert!(
        body["contents"][3]["parts"][0]
            .get("thoughtSignature")
            .is_none()
    );
    assert_eq!(body["contents"][5]["parts"], done("dGhyZWU="));
}

#[test]
fn a_history_that_does_not_line_up_replays_unsigned() {
    // State for two earlier prompts, but the request sends one.
    let (session, _) = started(HYDROGEN, vec![None, Some(saved(HYDROGEN, &signed_parts()))]);
    let mut body = request();
    let sent = body.clone();
    assert_eq!(session.apply(&mut body).restored, 0);
    assert_eq!(body, sent);
}

#[test]
fn turns_at_the_session_budget_still_save_the_newest_turn() {
    let big = "x".repeat(MAX_GEMINI_TURN_REPLAY_BYTES - 1024);
    let mut history: Vec<Option<GeminiReplay>> = Vec::new();
    for index in 0..12 {
        let (session, start) = started(HYDROGEN, history.clone());
        assert!(start.signed_turns <= 8, "{index}");
        let mut capture = Capture::new(session.clone());
        let text = format!("answer {index}");
        capture.event(
            &json!({"candidates":[{"finishReason":"STOP","content":{"parts":[
                {"text": text, "thoughtSignature": big}
            ]}}]}),
        );
        let saved = session.complete();
        assert!(saved.is_some(), "turn {index} saved nothing at the budget");
        history.push(saved);
    }
    // The newest turns are the ones a later turn replays.
    let (_, start) = started(HYDROGEN, history);
    assert_eq!(start.over_budget_turns, 12 - start.signed_turns);
    assert!(start.signed_turns >= 7);
}

#[test]
fn a_candidate_that_fails_to_restore_gives_way_to_a_later_match() {
    // An earlier round and this round call `lookup` with the same arguments
    // under different provider IDs.
    let round = |id: &str, signature: &str| json!([{"functionCall": {"id": id, "name":"lookup", "args":{}}, "thoughtSignature": signature}]);
    let (session, _) = started(HYDROGEN, Vec::new());
    for (id, signature) in [("call-1", "b25l"), ("call-2", "dHdv")] {
        let mut capture = Capture::new(session.clone());
        capture.event(&json!({"candidates":[{"finishReason":"STOP","content":{"parts":round(id, signature)}}]}));
        let mut body = json!({"contents":[{"role":"user","parts":[{"text":"look"}]}]});
        session.apply(&mut body);
    }
    // Only the second round reaches this request, under its own alias.
    let alias = call_alias("call-2");
    let mut body = json!({"contents":[
        {"role":"user","parts":[{"text":"look"}]},
        {"role":"model","parts":[{"functionCall":{"id":alias,"name":"lookup","args":{}}}]},
        {"role":"user","parts":[{"functionResponse":{"id":alias,"name":"lookup","response":{}}}]}
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(body["contents"][1]["parts"], round("call-2", "dHdv"));
}

/// The request Rig sends after rolling `signed_parts` back to its first call:
/// the text before it, the call, and the call's feedback.
fn rolled_back_request() -> Value {
    let first = call_alias("call-a_");
    json!({"contents":[
        {"role":"user","parts":[{"text":"find items"}]},
        {"role":"model","parts":[
            {"text":"One item"},
            {"functionCall":{"id":first,"name":"lookup","args":{"name":"private-demo"}}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":first,"name":"lookup","response":{"result":"retry"}}}
        ]}
    ]})
}

#[test]
fn a_response_rolled_back_to_a_call_restores_the_part_rig_sent() {
    let (session, _) = started(HYDROGEN, Vec::new());
    let mut capture = Capture::new(session.clone());
    capture.event(&json!({"candidates":[{
        "finishReason":"STOP",
        "content":{"role":"model","parts":signed_parts()}
    }]}));
    let mut body = rolled_back_request();
    assert_eq!(
        session.apply(&mut body),
        GeminiReplayApplied {
            restored: 1,
            unsigned: 0
        }
    );
    let parts = signed_parts();
    assert_eq!(
        body["contents"][1]["parts"],
        json!(parts.as_array().unwrap()[..4])
    );
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["id"],
        "call-a_"
    );
}

#[test]
fn a_saved_turn_never_restores_a_rolled_back_response() {
    let (session, _) = started(HYDROGEN, Vec::new());
    let mut capture = Capture::new(session.clone());
    capture.event(&json!({"candidates":[{
        "finishReason":"STOP",
        "content":{"role":"model","parts":signed_parts()}
    }]}));
    // Later turns get the state as saved, whether held in memory or loaded.
    let saved = session.complete().unwrap();
    assert!(
        saved
            .responses
            .iter()
            .all(|response| response.cuts.is_empty())
    );
    let loaded: GeminiReplay =
        serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
    assert!(loaded == saved);
    let (cold, _) = started(HYDROGEN, vec![Some(saved)]);
    let mut body = rolled_back_request();
    body["contents"]
        .as_array_mut()
        .unwrap()
        .push(json!({"role":"user","parts":[{"text":"continue"}]}));
    let sent = body.clone();
    assert_eq!(cold.apply(&mut body).unsigned, 1);
    assert_eq!(body, sent);
}

#[test]
fn feedback_the_loop_adds_mid_turn_keeps_the_turn_signed() {
    // One saved turn, then this turn: a call, a reply the loop rejected (a
    // tool call written as text), and the feedback it added before asking
    // again. The feedback is a user text message, so it counts as a prompt.
    let (session, _) = started(HYDROGEN, vec![Some(saved(HYDROGEN, &signed_parts()))]);
    let call = json!([{"functionCall": {"id":"call-x", "name":"lookup", "args":{"q":1}},
                       "thoughtSignature":"YQ=="}]);
    let text_call = json!([{"text":"call:default_api:lookup{q:2}", "thoughtSignature":"Yg=="}]);

    let mut body = request();
    Capture::new(session.clone())
        .event(&json!({"candidates":[{"finishReason":"STOP","content":{"parts":call}}]}));
    session.apply(&mut body);
    Capture::new(session.clone())
        .event(&json!({"candidates":[{"finishReason":"STOP","content":{"parts":text_call}}]}));

    let alias = call_alias("call-x");
    let mut retry = request();
    retry["contents"].as_array_mut().unwrap().extend([
        json!({"role":"model","parts":[{"functionCall":{"id":alias,"name":"lookup","args":{"q":1}}}]}),
        json!({"role":"user","parts":[{"functionResponse":{"id":alias,"name":"lookup","response":{}}}]}),
        json!({"role":"model","parts":[{"text":"call:default_api:lookup{q:2}"}]}),
        json!({"role":"user","parts":[{"text":"You wrote a tool call as text."}]}),
    ]);
    assert_eq!(
        session.apply(&mut retry),
        GeminiReplayApplied {
            restored: 3,
            unsigned: 0
        }
    );
    assert_eq!(retry["contents"][1]["parts"], signed_parts());
    assert_eq!(retry["contents"][4]["parts"], call);
    assert_eq!(retry["contents"][6]["parts"], text_call);
}

/// A loaded tool's call goes out as `CallLoadedTool` and is persisted under
/// the loaded tool's own name: the persisted turn still lines up with its
/// state, and the next request, which writes the call as `CallLoadedTool`
/// again, gets its signature back.
#[test]
fn a_call_through_call_loaded_tool_replays_signed() {
    let id = "call-edit";
    let saved = saved(
        HYDROGEN,
        &json!([{
            "functionCall": {
                "id": id,
                "name": "CallLoadedTool",
                "args": {"arguments": {"id": "deck"}, "name": "EditPresentation"},
            },
            "thoughtSignature": "Y2FsbA==",
        }]),
    );
    let persisted = [
        AssistantMessagePart::ToolCall {
            name: "EditPresentation".into(),
            json: json!({"id": "deck"}),
            id: id.into(),
        },
        AssistantMessagePart::ToolCallResponseJson {
            name: "EditPresentation".into(),
            json: json!({"edited": true}),
            id: id.into(),
        },
    ];
    assert!(saved.assistant_rounds(&persisted).is_some());

    let (session, _) = started(HYDROGEN, vec![Some(saved)]);
    let alias = call_alias(id);
    let mut body = json!({"contents": [
        {"role": "user", "parts": [{"text": "edit my deck"}]},
        {"role": "model", "parts": [{"functionCall": {
            "id": alias,
            "name": "CallLoadedTool",
            "args": {"name": "EditPresentation", "arguments": {"id": "deck"}},
        }}]},
        {"role": "user", "parts": [{"functionResponse": {
            "id": alias, "name": "CallLoadedTool", "response": {"result": "ok"},
        }}]},
        {"role": "user", "parts": [{"text": "again"}]},
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(
        body["contents"][1]["parts"][0]["thoughtSignature"],
        json!("Y2FsbA==")
    );
}

/// A signed `CallLoadedTool` call whose nested integer arrived as a JSON string
/// keeps its raw wire arguments through `FixedToolsModel::lay_out` and
/// persisted history, so Gemini thought signatures match on both the live
/// follow-up request and cross-turn replay.
#[test]
fn a_call_through_call_loaded_tool_with_stringified_integer_replays_signed() {
    use crate::agent_loop::ToolSearch;
    use crate::model::fixed_tools::FixedToolsModel;
    use ai_toolset::SearchableTool;
    use rig_core::OneOrMany;
    use rig_core::completion::CompletionRequest;
    use rig_core::message::{AssistantContent, Message, ToolCall, ToolFunction};
    use std::collections::HashSet;
    use std::sync::Arc;

    let id = "call-query";
    let raw_inner = json!({"insight_id": "a1", "limit": "50"});
    let catalog = vec![SearchableTool {
        name: "QueryInsight".to_owned(),
        description: "Run an insight.".to_owned(),
        schema: serde_json::from_value(json!({
            "type": "object",
            "properties": {
                "insight_id": {"type": "string"},
                "limit": {"type": "integer"},
            },
            "required": ["insight_id"],
        }))
        .unwrap(),
    }];
    let tool_search = ToolSearch {
        catalog: Arc::new(catalog),
        eager: Arc::new(HashSet::from(["LoadTools".to_owned()])),
    };
    let fixed = FixedToolsModel::new((), &tool_search);
    let laid_out = fixed.lay_out(CompletionRequest {
        model: None,
        preamble: None,
        chat_history: OneOrMany::one(Message::Assistant {
            id: None,
            content: OneOrMany::one(AssistantContent::ToolCall(ToolCall::new(
                id.to_owned(),
                ToolFunction::new(
                    "CallLoadedTool".to_owned(),
                    json!({"arguments": raw_inner, "name": "QueryInsight"}),
                ),
            ))),
        }),
        documents: vec![],
        tools: vec![],
        temperature: None,
        max_tokens: None,
        tool_choice: None,
        additional_params: None,
        output_schema: None,
        record_telemetry_content: false,
    });
    let Message::Assistant { content, .. } = laid_out.chat_history.first_ref() else {
        panic!("expected assistant message");
    };
    let AssistantContent::ToolCall(rewritten) = content.first_ref() else {
        panic!("expected tool call");
    };
    // FixedToolsModel must keep `"limit": "50"` verbatim (never coerce to 50).
    assert_eq!(rewritten.function.arguments["arguments"], raw_inner);

    let saved = saved(
        HYDROGEN,
        &json!([{
            "functionCall": {
                "id": id,
                "name": "CallLoadedTool",
                "args": {"name": "QueryInsight", "arguments": raw_inner},
            },
            "thoughtSignature": "Y2FsbA==",
        }]),
    );
    let persisted = [
        AssistantMessagePart::ToolCall {
            name: "QueryInsight".into(),
            json: raw_inner.clone(),
            id: id.into(),
        },
        AssistantMessagePart::ToolCallResponseJson {
            name: "QueryInsight".into(),
            json: json!({"rows": []}),
            id: id.into(),
        },
    ];
    assert!(saved.assistant_rounds(&persisted).is_some());

    // Both live step 2 and cross-turn replay match and restore the signature.
    let (session, _) = started(HYDROGEN, vec![Some(saved)]);
    let alias = call_alias(id);
    let mut body = json!({"contents": [
        {"role": "user", "parts": [{"text": "run insight"}]},
        {"role": "model", "parts": [{"functionCall": {
            "id": alias,
            "name": "CallLoadedTool",
            "args": rewritten.function.arguments,
        }}]},
        {"role": "user", "parts": [{"functionResponse": {
            "id": alias, "name": "CallLoadedTool", "response": {"rows": []},
        }}]},
        {"role": "user", "parts": [{"text": "again"}]},
    ]});
    assert_eq!(session.apply(&mut body).restored, 1);
    assert_eq!(
        body["contents"][1]["parts"][0]["thoughtSignature"],
        json!("Y2FsbA==")
    );
}
