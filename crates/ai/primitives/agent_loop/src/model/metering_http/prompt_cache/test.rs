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
    ];
    for (response, expected) in cases {
        assert_eq!(
            provider_cache_miss(WireProtocol::Anthropic, &response),
            expected,
            "{response}"
        );
    }
}

#[test]
fn openai_diagnosis_reads_hits_as_none_and_keeps_new_reasons_bounded() {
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
            Some(ProviderCacheMiss::Unknown("region_changed".to_owned())),
        ),
        (
            json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"Not An Identifier!"}}),
            Some(ProviderCacheMiss::Unknown("unrecognized".to_owned())),
        ),
    ];
    for (response, expected) in cases {
        assert_eq!(
            provider_cache_miss(WireProtocol::Responses, &response),
            expected,
            "{response}"
        );
    }
    assert_eq!(
        provider_cache_miss(
            WireProtocol::Gemini,
            &json!({"prompt_cache_diagnostics":{"type":"cache_miss","reason":"tools_changed"}})
        ),
        None
    );
}

#[test]
fn moving_cache_markers_and_appending_turns_change_nothing() {
    let before = RequestShape::of(
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({"system":[{"type":"text","text":"s","cache_control":{"type":"ephemeral"}}],
            "messages":[{"role":"user","content":[{"type":"text","text":"a","cache_control":{"type":"ephemeral"}}]}]}),
    );
    let after = RequestShape::of(
        WireProtocol::Anthropic,
        "claude-opus-4-8",
        &json!({"system":[{"type":"text","text":"s"}],
            "messages":[{"role":"user","content":[{"type":"text","text":"a"}]},
                {"role":"assistant","content":"b","cache_control":{"type":"ephemeral"}}]}),
    );
    assert_eq!(after.changed_since(&before), DerivedCacheMiss::Unexplained);
}

#[test]
fn the_earliest_change_in_prefix_order_is_the_reason() {
    let body = json!({"model":"m","service_tier":"default","reasoning":{"effort":"low"},
        "tools":[{"type":"function","name":"a"}],
        "input":[{"role":"system","content":"s"},{"role":"user","content":"u"}]});
    let base = RequestShape::of(WireProtocol::Responses, "m", &body);
    let changed = |pointer: &str, value: Value| {
        let mut body = body.clone();
        if let Some(slot) = body.pointer_mut(pointer) {
            *slot = value;
        }
        RequestShape::of(WireProtocol::Responses, "m", &body).changed_since(&base)
    };
    assert_eq!(
        RequestShape::of(WireProtocol::Responses, "other", &body).changed_since(&base),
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
    assert_eq!(memory_changed.changed_section(&before), Some("memory"));
    assert_eq!(memory_dropped.changed_section(&before), Some("memory"));
    assert_eq!(before.changed_section(&memory_dropped), Some("memory"));
    assert_eq!(before.changed_section(&before), None);
}
