use super::*;

#[test]
fn connection_prompt_matches_the_lexical_service_request() {
    let prompt = AgentConnectionPrompt {
        agent_tag: "@codex".into(),
        message: "Connect Codex, then mention me again.".into(),
        chip: AgentConnectionChip {
            app_slug: "codex-cloud".into(),
            name: "Codex".into(),
            target: "harness".into(),
        },
    };
    let wire = serde_json::to_value(AgentConnectionPromptRequest {
        connection_prompt: &prompt,
    })
    .unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "connectionPrompt": {
                "agentTag": "@codex",
                "message": "Connect Codex, then mention me again.",
                "chip": { "appSlug": "codex-cloud", "name": "Codex", "target": "harness" }
            }
        })
    );
}

#[test]
fn markdown_snapshot_options_preserve_omitted_and_empty_pins() {
    let omitted = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "",
        initial_pins: MarkdownSnapshotOptions::default().initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(omitted, serde_json::json!({ "markdown": "" }));

    let explicit = MarkdownSnapshotOptions {
        initial_pins: Some(vec![]),
    };
    let empty = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "",
        initial_pins: explicit.initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(
        empty,
        serde_json::json!({ "markdown": "", "initialPins": [] })
    );

    let populated = MarkdownSnapshotOptions {
        initial_pins: Some(vec!["field".into()]),
    };
    let pinned = serde_json::to_value(MarkdownSnapshotRequest {
        markdown: "# Task body",
        initial_pins: populated.initial_pins.as_deref(),
    })
    .unwrap();
    assert_eq!(
        pinned,
        serde_json::json!({ "markdown": "# Task body", "initialPins": ["field"] })
    );
}

/// A refusal keeps its status and whether the document was missing, never
/// the body, which can quote document content.
#[test]
fn an_unexpected_response_keeps_no_body() {
    let missing = UnexpectedResponse::new(
        reqwest::StatusCode::NOT_FOUND,
        r#"{"message":"Document not found"}"#,
    );
    assert!(missing.is_document_not_found());
    let refused = UnexpectedResponse::new(
        reqwest::StatusCode::BAD_REQUEST,
        r#"{"message":"SENTINEL ada@example.com wrote this"}"#,
    );
    assert!(!refused.is_document_not_found());
    let text = format!("{refused} {refused:?}");
    assert!(!text.contains("SENTINEL"), "{text}");
    assert!(text.contains("400"), "{text}");
}
