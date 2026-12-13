//! Exercise SDK logging with an isolated subscriber; unrelated parallel tests
//! must not alter callsite registration while the capture is active.
use bytes::Bytes;
use serde_json::json;
use tracing::instrument::WithSubscriber;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::method};
use {
    dictation_core::DictationError, dictation_core::Recording,
    dictation_core::TranscriptionProvider, dictation_outbound::OpenaiApiKey,
    dictation_outbound::WhisperApiBase, dictation_outbound::WhisperModel,
    dictation_outbound::WhisperTranscriber,
};

#[derive(Clone, Default)]
struct CapturedLogs(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for CapturedLogs {
    type Writer = Self;
    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

#[tokio::test]
async fn malformed_provider_responses_never_log_transcript_content() {
    for (status, model, expected_model) in [
        (200, WhisperModel::Unset, "whisper-1"),
        (400, WhisperModel::Unset, "whisper-1"),
        (
            400,
            WhisperModel::Comptime("custom-transcribe"),
            "custom-transcribe",
        ),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_json(
                json!({"text": "PRIVATE_TRANSCRIPT_SENTINEL", "duration": "invalid"}),
            ))
            .expect(1)
            .mount(&server)
            .await;
        let logs = CapturedLogs::default();
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .with_max_level(tracing::Level::TRACE)
            .with_writer(logs.clone())
            .finish();
        let transcriber = WhisperTranscriber::new(
            &OpenaiApiKey::Comptime("test-server-key"),
            &WhisperApiBase::Runtime(format!("{}/v1", server.uri()).into()),
            &model,
        )
        .unwrap();
        let recording = Recording::new(
            Bytes::from_static(include_bytes!("../../fixtures/tone.ogg")),
            None,
        )
        .unwrap();
        let result = transcriber
            .transcribe(recording)
            .with_subscriber(subscriber)
            .await;
        assert_eq!(result, Err(DictationError::Provider));
        let output = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
        assert!(
            output.contains("Whisper request failed") && output.contains("invalid_response"),
            "sanitized diagnostics must remain visible: {output}"
        );
        assert!(!output.contains("PRIVATE_TRANSCRIPT_SENTINEL"));
        assert!(!output.contains("test-server-key"));
        assert!(
            output.contains("whisper.transcribe")
                && output.contains(&format!("gen_ai.request.model=\"{expected_model}\""))
                && output.contains(&format!("otel.name=transcribe {expected_model}")),
            "span must report the requested model: {output}"
        );
    }
}
