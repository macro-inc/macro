use ai_usage::financial::TrustedTokenUsage;

use super::*;

const RESPONSES_SSE: &str = "event: response.created\n\
data: {\"type\":\"response.created\",\"response\":{\"id\":\"resp_1\",\"status\":\"in_progress\"}}\n\
\n\
event: response.output_text.delta\n\
data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\
\n\
event: response.completed\n\
data: {\"type\":\"response.completed\",\"response\":{\"id\":\"resp_1\",\"status\":\"completed\",\"service_tier\":\"default\",\"usage\":{\"input_tokens\":1200,\"input_tokens_details\":{\"cached_tokens\":1000},\"output_tokens\":90,\"output_tokens_details\":{\"reasoning_tokens\":40},\"total_tokens\":1290}}}\n\
\n";

#[test]
fn a_responses_stream_split_anywhere_reports_its_final_usage() {
    for piece in [1, 7, 64, RESPONSES_SSE.len()] {
        let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
        for chunk in RESPONSES_SSE.as_bytes().chunks(piece) {
            usage.observe_chunk(chunk);
        }
        assert_eq!(usage.outcome(), ProviderOutcome::Succeeded);
        assert_eq!(usage.outcome(), ProviderOutcome::Succeeded);
        assert_eq!(
            usage.evidence(),
            UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(200, 50, 1000, 0, 40))
        );
        assert_eq!(
            usage.request_id().map(ProviderRequestId::as_str),
            Some("resp_1")
        );
        assert_eq!(usage.delivered_speed(), Some("default"));
        assert_eq!(usage.stop_reason(), Some("completed"));
    }
}

#[test]
fn a_stream_cut_before_its_end_is_interrupted() {
    let cut = &RESPONSES_SSE[..RESPONSES_SSE.find("event: response.completed").unwrap()];
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, Some("req_9"));
    usage.observe_chunk(cut.as_bytes());
    usage.broke();
    assert_ne!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(usage.outcome(), ProviderOutcome::Unknown);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Missing(UnresolvedReason::Interrupted)
    );
    assert_eq!(
        usage.request_id().map(ProviderRequestId::as_str),
        Some("req_9")
    );
}

#[test]
fn a_stream_that_ended_without_its_terminal_event_did_not_finish() {
    let cut = &RESPONSES_SSE[..RESPONSES_SSE.find("event: response.completed").unwrap()];
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
    usage.observe_chunk(cut.as_bytes());
    assert_ne!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Missing(UnresolvedReason::Interrupted)
    );
}

#[test]
fn a_failed_response_is_not_finished_and_keeps_its_usage() {
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
    usage.observe_chunk(
        b"data: {\"type\":\"response.failed\",\"response\":{\"id\":\"resp_2\",\"status\":\"failed\",\"usage\":{\"input_tokens\":10,\"output_tokens\":0,\"total_tokens\":10}}}\n\n",
    );
    assert_ne!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(usage.outcome(), ProviderOutcome::Failed);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(10, 0, 0, 0, 0))
    );
}

#[test]
fn a_whole_json_body_reports_its_usage() {
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
    usage.observe_body(
        br#"{"id":"resp_3","status":"completed","service_tier":"default","usage":{"input_tokens":30,"output_tokens":5,"total_tokens":35}}"#,
    );
    assert_eq!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(30, 5, 0, 0, 0))
    );
}

#[test]
fn an_error_body_is_a_failure_without_usage() {
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
    usage.observe_body(br#"{"error":{"type":"invalid_request_error","message":"bad"}}"#);
    assert_ne!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(usage.outcome(), ProviderOutcome::Failed);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Missing(UnresolvedReason::UsageNotReported)
    );
}

#[test]
fn a_terminal_event_longer_than_the_event_bound_still_reports_its_usage() {
    // The answer's text, escapes, multi-byte characters and a surrogate pair
    // repeated well past the 1 MiB event bound.
    let text = "long answer \\\"quoted\\\" \\n é 漢 \\ud83d\\ude00 ".repeat(200_000);
    let event = format!(
        "event: response.completed\r\n\
data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_3\",\"status\":\"completed\",\"output\":[{{\"type\":\"message\",\"content\":[{{\"type\":\"output_text\",\"text\":\"{text}\"}}]}}],\"usage\":{{\"input_tokens\":10,\"output_tokens\":2000000,\"total_tokens\":2000010}}}}}}\r\n\
\r\n"
    );
    assert!(event.len() > 4 * 1024 * 1024);
    for piece in [1, 4093, 65_536] {
        let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
        for chunk in event.as_bytes().chunks(piece) {
            usage.observe_chunk(chunk);
        }
        assert_eq!(
            usage.outcome(),
            ProviderOutcome::Succeeded,
            "split into {piece}-byte chunks"
        );
        assert_eq!(
            usage.evidence(),
            UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(10, 2_000_000, 0, 0, 0))
        );
        assert_eq!(
            usage.request_id().map(ProviderRequestId::as_str),
            Some("resp_3")
        );
    }
}

#[test]
fn a_long_string_cut_after_a_high_surrogate_waits_for_its_low_half() {
    // The cut point lands right after a high surrogate's escape.
    let padding = "a".repeat(1018);
    let event = format!(
        "data: {{\"type\":\"response.completed\",\"response\":{{\"id\":\"resp_4\",\"status\":\"completed\",\"instructions\":\"{padding}\\ud83d\\ude00tail\",\"usage\":{{\"input_tokens\":1,\"output_tokens\":1,\"total_tokens\":2}}}}}}\n\n"
    );
    let mut usage = PassthroughUsage::new(WireProtocol::Responses, None);
    usage.observe_chunk(event.as_bytes());
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(1, 1, 0, 0, 0))
    );
}

#[test]
fn a_gemini_answer_that_wrote_nothing_still_bills_its_prompt_and_thoughts() {
    let mut usage = PassthroughUsage::new(WireProtocol::Gemini, None);
    usage.observe_chunk(
        b"data: {\"candidates\":[{\"finishReason\":\"MAX_TOKENS\"}],\"usageMetadata\":{\"promptTokenCount\":500,\"cachedContentTokenCount\":200,\"thoughtsTokenCount\":64,\"totalTokenCount\":564},\"responseId\":\"gem_2\"}\n\n",
    );
    assert_eq!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(300, 0, 200, 0, 64))
    );
    assert_eq!(usage.stop_reason(), Some("MAX_TOKENS"));
}

#[test]
fn a_blocked_gemini_prompt_ends_the_answer_and_bills_the_prompt() {
    let mut usage = PassthroughUsage::new(WireProtocol::Gemini, None);
    usage.observe_chunk(
        b"data: {\"promptFeedback\":{\"blockReason\":\"SAFETY\"},\"usageMetadata\":{\"promptTokenCount\":40,\"totalTokenCount\":40}}\n\n",
    );
    assert_eq!(usage.outcome(), ProviderOutcome::Succeeded);
    assert_eq!(
        usage.evidence(),
        UsageEvidence::Reported(TrustedTokenUsage::from_disjoint(40, 0, 0, 0, 0))
    );
    assert_eq!(usage.stop_reason(), Some("SAFETY"));
}
