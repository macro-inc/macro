use super::*;
use async_openai::config::Config;
use bytes::Bytes;
use dictation_core::AudioFormat;
use serde_json::json;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

/// Minimal Ogg page header so container detection yields `.ogg`.
const OGG_HEADER: &[u8] = b"OggS\x00\x02\x00\x00\x00\x00\x00\x00\x00\x00";

fn transcriber(server: &MockServer) -> WhisperTranscriber {
    let api_key = OpenaiApiKey::new_testing("test-server-key");
    WhisperTranscriber::new(
        &api_key,
        &WhisperApiBase::Runtime(format!("{}/v1", server.uri()).into()),
        &WhisperModel::new_unset(),
    )
    .unwrap()
}

fn recording() -> Recording {
    Recording::new(Bytes::from_static(OGG_HEADER), Some("en".parse().unwrap())).unwrap()
}

fn multipart_body(request: &Request) -> String {
    String::from_utf8_lossy(&request.body).into_owned()
}

#[tokio::test]
async fn posts_whisper_multipart_with_server_credential_and_reads_duration() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .and(header("authorization", "Bearer test-server-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "task": "transcribe",
            "language": "english",
            "duration": 2.5,
            "text": "Hello.",
            "segments": []
        })))
        .expect(1)
        .mount(&server)
        .await;

    let transcript = transcriber(&server).transcribe(recording()).await.unwrap();

    assert_eq!(transcript.text, "Hello.");
    assert_eq!(transcript.duration_seconds, 2.5);
    let requests = server.received_requests().await.unwrap();
    let body = multipart_body(&requests[0]);
    for expected in [
        "name=\"model\"\r\n\r\nwhisper-1",
        "name=\"response_format\"\r\n\r\nverbose_json",
        "name=\"language\"\r\n\r\nen",
        "filename=\"dictation.ogg\"",
        "OggS",
    ] {
        assert!(body.contains(expected), "missing {expected:?} in {body:?}");
    }
    assert_eq!(recording().format(), AudioFormat::Ogg);
}

#[tokio::test]
async fn rejects_responses_without_billable_duration() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "text": "Only text." })))
        .mount(&server)
        .await;

    assert_eq!(
        transcriber(&server).transcribe(recording()).await,
        Err(DictationError::Provider)
    );
}

#[test]
fn rejects_empty_credentials_at_construction() {
    assert!(matches!(
        WhisperTranscriber::new(
            &OpenaiApiKey::new_testing("  "),
            &WhisperApiBase::new_unset(),
            &WhisperModel::new_unset(),
        ),
        Err(WhisperConfigError::EmptyApiKey)
    ));
}

#[tokio::test]
async fn maps_provider_rejections_to_a_content_free_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "error": {
                "message": "Invalid file format.",
                "type": "invalid_request_error",
                "param": "file",
                "code": null
            }
        })))
        .expect(1)
        .mount(&server)
        .await;

    let error = transcriber(&server)
        .transcribe(recording())
        .await
        .unwrap_err();

    assert_eq!(error, DictationError::Provider);
}

#[test]
fn defaults_to_the_public_api_and_whisper_1_without_overrides() {
    let transcriber = WhisperTranscriber::new(
        &OpenaiApiKey::new_testing("test-server-key"),
        &WhisperApiBase::new_unset(),
        &WhisperModel::new_unset(),
    )
    .unwrap();

    assert_eq!(transcriber.client.config().api_base(), DEFAULT_API_BASE);
    assert_eq!(transcriber.model_id(), "whisper-1");
}

#[test]
fn treats_empty_overrides_as_unset() {
    let transcriber = WhisperTranscriber::new(
        &OpenaiApiKey::new_testing("test-server-key"),
        &WhisperApiBase::Runtime(" ".into()),
        &WhisperModel::Runtime("".into()),
    )
    .unwrap();

    assert_eq!(transcriber.client.config().api_base(), DEFAULT_API_BASE);
    assert_eq!(transcriber.model_id(), "whisper-1");
}

#[tokio::test]
async fn sends_the_configured_model_to_the_configured_base() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/audio/transcriptions"))
        .and(header("authorization", "Bearer test-server-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "duration": 1.5,
            "text": "Configured."
        })))
        .expect(1)
        .mount(&server)
        .await;
    let transcriber = WhisperTranscriber::new(
        &OpenaiApiKey::new_testing("test-server-key"),
        &WhisperApiBase::Runtime(format!("{}/v1", server.uri()).into()),
        &WhisperModel::new_testing("custom-transcribe"),
    )
    .unwrap();

    let transcript = transcriber.transcribe(recording()).await.unwrap();

    assert_eq!(transcript.text, "Configured.");
    assert_eq!(transcriber.model_id(), "custom-transcribe");
    let requests = server.received_requests().await.unwrap();
    let body = multipart_body(&requests[0]);
    assert!(
        body.contains("name=\"model\"\r\n\r\ncustom-transcribe\r\n"),
        "missing configured model in {body:?}"
    );
}
