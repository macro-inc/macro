use crate::accumulator::*;
use crate::stream::{McpInfo, StreamPart, ToolCall, ToolResponse, Usage};
use crate::types::AssistantMessagePart;
use serde_json::json;

fn content(s: &str) -> StreamPart {
    StreamPart::Content(s.to_owned())
}

fn thinking(s: &str) -> StreamPart {
    StreamPart::Thinking(s.to_owned())
}

fn tool_call(id: &str, name: &str) -> StreamPart {
    StreamPart::ToolCall(ToolCall {
        id: id.to_owned(),
        name: name.to_owned(),
        json: json!({"q": "x"}),
        mcp: None,
    })
}

#[test]
fn consecutive_text_is_merged_on_access() {
    let mut acc = StreamAccumulator::new();
    acc.push(content("Hello"));
    acc.push(content(", "));
    acc.push(content("world"));

    assert_eq!(
        acc.into_parts(),
        vec![AssistantMessagePart::Text {
            text: "Hello, world".to_owned()
        }]
    );
}

#[test]
fn consecutive_thinking_is_merged_on_access() {
    let mut acc = StreamAccumulator::new();
    acc.push(thinking("Let me "));
    acc.push(thinking("think."));

    assert_eq!(
        acc.into_parts(),
        vec![AssistantMessagePart::Thinking {
            thinking: "Let me think.".to_owned()
        }]
    );
}

#[test]
fn text_separated_by_a_tool_call_is_not_merged() {
    let mut acc = StreamAccumulator::new();
    acc.push(content("before"));
    acc.push(tool_call("c1", "search"));
    acc.push(content("after"));

    assert_eq!(
        acc.into_parts(),
        vec![
            AssistantMessagePart::Text {
                text: "before".to_owned()
            },
            AssistantMessagePart::ToolCall {
                name: "search".to_owned(),
                json: json!({"q": "x"}),
                id: "c1".to_owned(),
            },
            AssistantMessagePart::Text {
                text: "after".to_owned()
            },
        ]
    );
}

#[test]
fn text_and_thinking_are_not_merged_together() {
    let mut acc = StreamAccumulator::new();
    acc.push(thinking("reasoning"));
    acc.push(content("answer"));

    assert_eq!(
        acc.into_parts(),
        vec![
            AssistantMessagePart::Thinking {
                thinking: "reasoning".to_owned()
            },
            AssistantMessagePart::Text {
                text: "answer".to_owned()
            },
        ]
    );
}

#[test]
fn push_returns_the_unmerged_part_for_forwarding() {
    let mut acc = StreamAccumulator::new();

    let first = acc.push(content("Hel")).cloned();
    assert_eq!(
        first,
        Some(AssistantMessagePart::Text {
            text: "Hel".to_owned()
        })
    );

    let second = acc.push(content("lo")).cloned();
    assert_eq!(
        second,
        Some(AssistantMessagePart::Text {
            text: "lo".to_owned()
        }),
        "individual deltas are returned unmerged so consumers can stream them"
    );

    // ...but accessing the accumulated parts merges them.
    assert_eq!(
        acc.into_parts(),
        vec![AssistantMessagePart::Text {
            text: "Hello".to_owned()
        }]
    );
}

#[test]
fn empty_text_and_thinking_are_skipped() {
    let mut acc = StreamAccumulator::new();
    assert!(acc.push(content("")).is_none());
    assert!(acc.push(thinking("")).is_none());
    assert!(acc.is_empty());
    assert!(acc.into_parts().is_empty());
}

#[test]
fn usage_events_are_ignored() {
    let mut acc = StreamAccumulator::new();
    assert!(
        acc.push(StreamPart::Usage(Usage {
            input_tokens: 10,
            output_tokens: 20,
        }))
        .is_none()
    );
    assert!(acc.is_empty());
}

#[test]
fn mcp_tool_calls_preserve_service_info() {
    let mut acc = StreamAccumulator::new();
    acc.push(StreamPart::ToolCall(ToolCall {
        id: "call_mcp".to_owned(),
        name: "slack__slack_search".to_owned(),
        json: json!({"query": "standup"}),
        mcp: Some(McpInfo {
            service: "slack".to_owned(),
            tool_name: "slack_search".to_owned(),
            display_name: Some("Search Slack".to_owned()),
        }),
    }));

    assert_eq!(
        acc.into_parts(),
        vec![AssistantMessagePart::McpToolCall {
            name: "slack_search".to_owned(),
            service: "slack".to_owned(),
            display_name: Some("Search Slack".to_owned()),
            json: json!({"query": "standup"}),
            id: "call_mcp".to_owned(),
        }]
    );
}

#[test]
fn tool_responses_convert_to_parts() {
    let mut acc = StreamAccumulator::new();
    acc.push(StreamPart::ToolResponse(ToolResponse::Json {
        id: "c1".to_owned(),
        name: "search".to_owned(),
        json: json!({"results": []}),
    }));
    acc.push(StreamPart::ToolResponse(ToolResponse::Err {
        id: "c2".to_owned(),
        name: "delete".to_owned(),
        description: "permission denied".to_owned(),
    }));

    assert_eq!(
        acc.into_parts(),
        vec![
            AssistantMessagePart::ToolCallResponseJson {
                name: "search".to_owned(),
                json: json!({"results": []}),
                id: "c1".to_owned(),
            },
            AssistantMessagePart::ToolCallErr {
                name: "delete".to_owned(),
                description: "permission denied".to_owned(),
                id: "c2".to_owned(),
            },
        ]
    );
}

#[test]
fn parts_does_not_consume_and_matches_into_parts() {
    let mut acc = StreamAccumulator::new();
    acc.push(content("a"));
    acc.push(content("b"));

    let borrowed = acc.parts();
    let owned = acc.into_parts();
    assert_eq!(borrowed, owned);
    assert_eq!(
        owned,
        vec![AssistantMessagePart::Text {
            text: "ab".to_owned()
        }]
    );
}

#[test]
fn rounds_are_recorded_by_the_tool_calls_before_them() {
    let round = |reasoning: Vec<rig_core::message::Reasoning>| {
        StreamPart::ModelRound(crate::ModelRound {
            model: "openai/gpt-6.2-sol".to_owned(),
            reasoning,
        })
    };
    let mut acc = StreamAccumulator::new();
    assert!(acc.rounds().is_none());
    acc.push(content("looking"));
    assert!(acc.push(round(Vec::new())).is_none());
    acc.push(tool_call("a", "Search"));
    acc.push(round(vec![rig_core::message::Reasoning::new("r")]));
    acc.push(tool_call("b", "Search"));
    acc.push(round(Vec::new()));

    let rounds = acc.rounds().expect("rounds were reported");
    assert!(rounds.is_for_model("openai/gpt-6.2-sol"));
    assert!(!rounds.is_for_model("anthropic/claude-sonnet-5-5"));
    let starts: Vec<usize> = rounds
        .rounds()
        .iter()
        .map(|round| round.first_call)
        .collect();
    assert_eq!(starts, vec![0, 1, 2]);
    assert_eq!(acc.into_parts().len(), 3);
}

#[test]
fn opaque_reasoning_bytes_excludes_visible_thinking_text() {
    let mut openai = rig_core::message::Reasoning::new("");
    openai.content = vec![
        rig_core::message::ReasoningContent::Summary("visible summary".to_owned()),
        rig_core::message::ReasoningContent::Encrypted("1234567890".to_owned()),
    ];
    let mut anthropic = rig_core::message::Reasoning::new("");
    anthropic.content = vec![
        rig_core::message::ReasoningContent::Text {
            text: "visible thinking text".to_owned(),
            signature: Some("sig123".to_owned()),
        },
        rig_core::message::ReasoningContent::Redacted {
            data: "opaque!".to_owned(),
        },
    ];
    let mut acc = StreamAccumulator::new();
    acc.push(StreamPart::ModelRound(crate::ModelRound {
        model: "openai/gpt-6.2-sol".to_owned(),
        reasoning: vec![openai, anthropic],
    }));

    let rounds = acc.rounds().expect("rounds were reported");
    // 10 (encrypted) + 6 (signature) + 7 (redacted); visible summary/text excluded.
    assert_eq!(rounds.opaque_reasoning_bytes(), 23);
}
