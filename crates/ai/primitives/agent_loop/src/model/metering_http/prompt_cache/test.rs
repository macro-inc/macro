use super::*;
use crate::system_prompt::PromptSection;

#[test]
fn anthropic_diagnosis_reads_null_as_no_divergence_and_a_null_reason_as_pending() {
    let cases = [
        (json!({"id":"msg_1"}), None),
        (json!({"id":"msg_1","diagnostics":null}), None),
        (
            json!({"diagnostics":{"cache_miss_reason":null}}),
            Some(ProviderCacheMiss::Pending),
        ),
        (
            json!({"diagnostics":{"cache_miss_reason":{"type":"messages_changed","cache_missed_input_tokens":12}}}),
            Some(ProviderCacheMiss::MessagesChanged),
        ),
        (
            json!({"diagnostics":{"cache_miss_reason":{"type":"previous_message_not_found"}}}),
            Some(ProviderCacheMiss::ComparisonNotFound),
        ),
        (
            json!({"diagnostics":{"cache_miss_reason":{"type":"alice_smith"}}}),
            Some(ProviderCacheMiss::Unknown),
        ),
    ];
    for (response, expected) in cases {
        assert_eq!(
            provider_cache_miss(DiagnosticEndpoint::AnthropicMessages, &response),
            expected,
            "{response}"
        );
    }
}

#[test]
fn openai_diagnosis_reads_hits_as_none_and_collapses_unknowns_to_fixed_unknown() {
    let cases = [
        (json!({"id":"resp_1"}), None),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_hit"}}),
            None,
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"context_compacted"}}),
            Some(ProviderCacheMiss::ContextCompacted),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"unavailable"}}),
            Some(ProviderCacheMiss::Unavailable),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"region_changed"}}),
            Some(ProviderCacheMiss::Unknown),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"alice_smith"}}),
            Some(ProviderCacheMiss::Unknown),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"5551234567"}}),
            Some(ProviderCacheMiss::Unknown),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"Not An Identifier!"}}),
            Some(ProviderCacheMiss::Unknown),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":""}}),
            Some(ProviderCacheMiss::Unknown),
        ),
    ];
    for (response, expected) in cases {
        let got = provider_cache_miss(DiagnosticEndpoint::OpenAiResponses, &response);
        assert_eq!(got, expected, "{response}");
        if let Some(reason) = got
            && reason == ProviderCacheMiss::Unknown
        {
            assert_eq!(reason.as_str(), "unknown");
        }
    }
}

#[test]
fn diagnostic_endpoint_requires_exact_official_https_endpoint() {
    let req = |uri: &str| Request::builder().uri(uri).body(()).unwrap();
    assert_eq!(
        DiagnosticEndpoint::from_request(
            "anthropic",
            WireProtocol::Anthropic,
            &req("https://api.anthropic.com/v1/messages")
        ),
        Some(DiagnosticEndpoint::AnthropicMessages)
    );
    assert_eq!(
        DiagnosticEndpoint::from_request(
            "anthropic",
            WireProtocol::Anthropic,
            &req("https://api.anthropic.com:443/v1/messages")
        ),
        Some(DiagnosticEndpoint::AnthropicMessages)
    );
    assert_eq!(
        DiagnosticEndpoint::from_request(
            "openai",
            WireProtocol::Responses,
            &req("https://api.openai.com/v1/responses")
        ),
        Some(DiagnosticEndpoint::OpenAiResponses)
    );
    for (provider, protocol, uri) in [
        (
            "anthropic",
            WireProtocol::Anthropic,
            "http://api.anthropic.com/v1/messages",
        ),
        (
            "anthropic",
            WireProtocol::Anthropic,
            "https://api.anthropic.com:8443/v1/messages",
        ),
        (
            "anthropic",
            WireProtocol::Anthropic,
            "https://api.anthropic.com/v1/complete",
        ),
        (
            "anthropic",
            WireProtocol::Anthropic,
            "https://api.anthropic.com/v1/messages?foo=bar",
        ),
        (
            "openai",
            WireProtocol::Responses,
            "http://api.openai.com/v1/responses",
        ),
        (
            "openai",
            WireProtocol::Responses,
            "https://api.openai.com:8443/v1/responses",
        ),
        (
            "openai",
            WireProtocol::Responses,
            "https://api.openai.com/v1/chat/completions",
        ),
        (
            "openai",
            WireProtocol::ChatCompletions,
            "https://api.openai.com/v1/responses",
        ),
        (
            "fireworks",
            WireProtocol::Responses,
            "https://api.openai.com/v1/responses",
        ),
        (
            "openai",
            WireProtocol::Responses,
            "https://proxy.example.test/v1/responses",
        ),
    ] {
        assert_eq!(
            DiagnosticEndpoint::from_request(provider, protocol, &req(uri)),
            None,
            "{provider} {protocol:?} {uri}"
        );
    }
}

#[test]
fn response_id_validation_rejects_empty_wrong_prefix_malformed_and_oversized_ids() {
    assert!(valid_response_id(
        DiagnosticEndpoint::AnthropicMessages,
        "msg_01XFDUDYJgAACzvnptvVoYEL"
    ));
    assert!(valid_response_id(
        DiagnosticEndpoint::OpenAiResponses,
        "resp_67ccd2bf17f0819081ff3bb2cf6508e6"
    ));
    let exact_max = format!("resp_{}", "a".repeat(MAX_RESPONSE_ID_LEN - 5));
    let too_long = format!("resp_{}", "a".repeat(MAX_RESPONSE_ID_LEN - 4));
    assert!(valid_response_id(
        DiagnosticEndpoint::OpenAiResponses,
        &exact_max
    ));
    assert!(!valid_response_id(
        DiagnosticEndpoint::OpenAiResponses,
        &too_long
    ));

    for bad in [
        "",
        "msg_",
        "resp_1",
        "msg_bad/path",
        "msg_with space",
        "msg_bad\nid",
    ] {
        assert!(
            !valid_response_id(DiagnosticEndpoint::AnthropicMessages, bad),
            "anthropic should reject {bad:?}"
        );
    }
    for bad in [
        "",
        "resp_",
        "msg_1",
        "resp_bad/path",
        "resp_with space",
        "resp_bad.dot",
    ] {
        assert!(
            !valid_response_id(DiagnosticEndpoint::OpenAiResponses, bad),
            "openai should reject {bad:?}"
        );
    }
}

#[test]
fn comparison_reference_expires_after_ttl() {
    let recorded_at = Instant::now();
    let reference = ComparisonReference {
        endpoint: DiagnosticEndpoint::OpenAiResponses,
        credential: CredentialScope::of(1, &HeaderMap::new()),
        model: "gpt-6-astra".to_owned(),
        response_id: "resp_1".to_owned(),
        recorded_at,
    };
    assert!(reference.is_fresh(recorded_at));
    assert!(reference.is_fresh(recorded_at + COMPARISON_ID_TTL));
    assert!(!reference.is_fresh(recorded_at + COMPARISON_ID_TTL + Duration::from_secs(1)));
}

#[test]
fn same_model_name_on_different_provider_or_protocol_counts_as_model_changed() {
    let body = json!({"model":"shared","messages":[{"role":"user","content":"hi"}]});
    let openai_responses = RequestShape::of("openai", WireProtocol::Responses, "shared", &body);
    let fireworks_responses =
        RequestShape::of("fireworks", WireProtocol::Responses, "shared", &body);
    let openai_chat = RequestShape::of("openai", WireProtocol::ChatCompletions, "shared", &body);
    assert_eq!(
        fireworks_responses.changed_since(&openai_responses),
        DerivedCacheMiss::ModelChanged
    );
    assert_eq!(
        openai_chat.changed_since(&openai_responses),
        DerivedCacheMiss::ModelChanged
    );
}

#[test]
fn moving_cache_markers_and_appending_turns_change_nothing() {
    let before = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "tools":[{"name":"search","input_schema":{"type":"object"},"cache_control":{"type":"ephemeral"}}],
            "system":[{"type":"text","text":"s","cache_control":{"type":"ephemeral"}}],
            "messages":[
                {"role":"user","content":[{"type":"text","text":"a","cache_control":{"type":"ephemeral"}}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"1","content":[{"type":"text","text":"ok","cache_control":{"type":"ephemeral"}}]}]}
            ]
        }),
    );
    let after = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "tools":[{"name":"search","input_schema":{"type":"object"}}],
            "system":[{"type":"text","text":"s"}],
            "messages":[
                {"role":"user","content":[{"type":"text","text":"a"}]},
                {"role":"user","content":[{"type":"tool_result","tool_use_id":"1","content":[{"type":"text","text":"ok"}]}]},
                {"role":"assistant","content":"b","cache_control":{"type":"ephemeral"}}
            ]
        }),
    );
    assert_eq!(after.changed_since(&before), DerivedCacheMiss::Unexplained);
}

#[test]
fn cache_control_inside_tool_schemas_and_payloads_is_not_stripped() {
    let tool_v1 = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "tools":[{
                "name":"http_fetch",
                "input_schema":{"type":"object","properties":{"cache_control":{"type":"string"}}}
            }],
            "messages":[{"role":"user","content":"hi"}]
        }),
    );
    let tool_v2 = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "tools":[{
                "name":"http_fetch",
                "input_schema":{"type":"object","properties":{"cache_control":{"type":"boolean"}}}
            }],
            "messages":[{"role":"user","content":"hi"}]
        }),
    );
    assert_eq!(
        tool_v2.changed_since(&tool_v1),
        DerivedCacheMiss::ToolsChanged
    );

    let payload_v1 = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "messages":[{"role":"assistant","content":[{"type":"tool_use","id":"1","name":"http_fetch","input":{"cache_control":"no-store"}}]}]
        }),
    );
    let payload_v2 = RequestShape::of(
        "anthropic",
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({
            "messages":[{"role":"assistant","content":[{"type":"tool_use","id":"1","name":"http_fetch","input":{"cache_control":"public"}}]}]
        }),
    );
    assert_eq!(
        payload_v2.changed_since(&payload_v1),
        DerivedCacheMiss::HistoryChanged
    );

    let responses_v1 = RequestShape::of(
        "openai",
        WireProtocol::Responses,
        "gpt-6-astra",
        &json!({"input":[{"role":"user","content":"a","cache_control":{"type":"ephemeral"}}]}),
    );
    let responses_v2 = RequestShape::of(
        "openai",
        WireProtocol::Responses,
        "gpt-6-astra",
        &json!({"input":[{"role":"user","content":"a"}]}),
    );
    assert_eq!(
        responses_v2.changed_since(&responses_v1),
        DerivedCacheMiss::HistoryChanged
    );
}

#[test]
fn openai_responses_string_input_is_hashed_as_history() {
    let first = RequestShape::of(
        "openai",
        WireProtocol::Responses,
        "gpt-6-astra",
        &json!({"model":"gpt-6-astra","instructions":"be brief","input":"hello"}),
    );
    let same = RequestShape::of(
        "openai",
        WireProtocol::Responses,
        "gpt-6-astra",
        &json!({"model":"gpt-6-astra","instructions":"be brief","input":"hello"}),
    );
    let edited = RequestShape::of(
        "openai",
        WireProtocol::Responses,
        "gpt-6-astra",
        &json!({"model":"gpt-6-astra","instructions":"be brief","input":"goodbye"}),
    );
    assert_eq!(same.changed_since(&first), DerivedCacheMiss::Unexplained);
    assert_eq!(
        edited.changed_since(&first),
        DerivedCacheMiss::HistoryChanged
    );
}

#[test]
fn the_earliest_change_in_prefix_order_is_the_reason() {
    let body = json!({"model":"m","service_tier":"default","reasoning":{"effort":"low"},
        "tools":[{"type":"function","name":"a"}],
        "input":[{"role":"system","content":"s"},{"role":"user","content":"u"}]});
    let base = RequestShape::of("openai", WireProtocol::Responses, "m", &body);
    let changed = |pointer: &str, value: Value| {
        let mut body = body.clone();
        if let Some(slot) = body.pointer_mut(pointer) {
            *slot = value;
        }
        RequestShape::of("openai", WireProtocol::Responses, "m", &body).changed_since(&base)
    };
    assert_eq!(
        RequestShape::of("openai", WireProtocol::Responses, "other", &body).changed_since(&base),
        DerivedCacheMiss::ModelChanged
    );
    assert_eq!(
        changed("/service_tier", json!("priority")),
        DerivedCacheMiss::ServiceTierChanged
    );
    assert_eq!(
        changed("/reasoning/effort", json!("high")),
        DerivedCacheMiss::ReasoningEffortChanged
    );
    assert_eq!(
        changed("/tools/0/name", json!("b")),
        DerivedCacheMiss::ToolsChanged
    );
    assert_eq!(
        changed("/input/0/content", json!("t")),
        DerivedCacheMiss::SystemChanged
    );
    assert_eq!(
        changed("/input/1/content", json!("v")),
        DerivedCacheMiss::HistoryChanged
    );
}

#[test]
fn the_first_changed_section_is_named() {
    let section = |section, hash: &str| MeasuredSection {
        section,
        bytes: 10,
        hash: hash.to_owned(),
    };
    let shape = |sections: Vec<MeasuredSection>| RequestShape {
        provider: "openai".to_owned(),
        protocol: WireProtocol::Responses,
        model: "m".to_owned(),
        tier: 0,
        effort: 0,
        tools: 0,
        system: 0,
        history: vec![],
        sections: Some(sections.into()),
    };
    let before = shape(vec![
        section(PromptSection::Preamble, "1"),
        section(PromptSection::SessionNote, "2"),
        section(PromptSection::Memory, "3"),
    ]);
    let memory_changed = shape(vec![
        section(PromptSection::Preamble, "1"),
        section(PromptSection::SessionNote, "2"),
        section(PromptSection::Memory, "4"),
    ]);
    let memory_dropped = shape(vec![
        section(PromptSection::Preamble, "1"),
        section(PromptSection::SessionNote, "2"),
    ]);
    let with_following = shape(vec![
        section(PromptSection::Preamble, "1"),
        section(PromptSection::Memory, "3"),
        section(PromptSection::SdkDocs, "5"),
    ]);
    let middle_removed = shape(vec![
        section(PromptSection::Preamble, "1"),
        section(PromptSection::SdkDocs, "5"),
    ]);
    assert_eq!(memory_changed.changed_section(&before), Some("memory"));
    assert_eq!(memory_dropped.changed_section(&before), Some("memory"));
    assert_eq!(before.changed_section(&memory_dropped), Some("memory"));
    assert_eq!(
        middle_removed.changed_section(&with_following),
        Some("memory")
    );
    assert_eq!(
        with_following.changed_section(&middle_removed),
        Some("memory")
    );
    assert_eq!(before.changed_section(&before), None);
}
