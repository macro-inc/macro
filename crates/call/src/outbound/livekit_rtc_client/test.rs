use base64::Engine;
use livekit_api::access_token::AccessToken;
use livekit_api::services::{ServiceError, TwirpError, TwirpErrorCode};
use macro_user_id::user_id::MacroUserIdStr;
use sha2::{Digest, Sha256};

use super::*;
use crate::domain::models::CallError;
use crate::domain::ports::CallRtcClient as _;

const API_KEY: &str = "test-api-key";
const API_SECRET: &str = "test-api-secret-test-api-secret-test";

fn twirp(code: &str, msg: &str) -> ServiceError {
    ServiceError::Twirp(TwirpError::Twirp(TwirpErrorCode {
        code: code.to_string(),
        msg: msg.to_string(),
    }))
}

fn client() -> LivekitRtcClient {
    LivekitRtcClient::new("wss://lk.example", API_KEY, API_SECRET, None)
}

fn client_with_transcription_agent(agent_name: &str) -> LivekitRtcClient {
    LivekitRtcClient::new(
        "wss://lk.example",
        API_KEY,
        API_SECRET,
        Some(agent_name.to_owned()),
    )
}

fn sign_webhook(body: &str) -> String {
    let digest = Sha256::digest(body.as_bytes());
    let sha256 = base64::engine::general_purpose::STANDARD.encode(digest);
    AccessToken::with_api_key(API_KEY, API_SECRET)
        .with_sha256(&sha256)
        .to_jwt()
        .expect("webhook jwt")
}

fn participant_joined_body(identity: &str) -> String {
    serde_json::json!({
        "event": "participant_joined",
        "id": "EV_test",
        "createdAt": 1,
        "room": { "name": "room-1" },
        "participant": { "identity": identity }
    })
    .to_string()
}

fn receive_participant_joined(
    client: &LivekitRtcClient,
    identity: &str,
) -> Result<crate::domain::models::CallWebhookEvent, CallError> {
    let body = participant_joined_body(identity);
    let token = sign_webhook(&body);
    client.receive_webhook(&body, &token)
}

#[test]
fn room_composite_egress_uses_speaker_layout() {
    let request = build_room_composite_egress_request(
        "room-1",
        &EgressS3Config {
            bucket: "test-bucket".to_owned(),
            region: "us-east-1".to_owned(),
            access_key: "test-access-key".to_owned(),
            secret: "test-secret".to_owned(),
        },
    );

    assert_eq!(request.options.layout, "speaker");
}

#[tokio::test]
async fn verify_access_token_round_trips_identity_and_room() {
    let client = client();
    let identity = MacroUserIdStr::try_from_email("alice@example.com").unwrap();

    let token = client
        .generate_token("room-1", identity.clone())
        .await
        .expect("token mint is pure JWT crypto, no network");

    let verified = client.verify_access_token(&token).expect("token verifies");
    assert_eq!(verified.identity, identity.as_ref());
    assert_eq!(verified.room.as_deref(), Some("room-1"));
}

#[tokio::test]
async fn verify_access_token_rejects_token_signed_with_a_different_secret() {
    let identity = MacroUserIdStr::try_from_email("alice@example.com").unwrap();
    let token = client()
        .generate_token("room-1", identity)
        .await
        .expect("token mint is pure JWT crypto, no network");

    let other = LivekitRtcClient::new(
        "wss://lk.example",
        "test-api-key",
        "a-completely-different-secret-value!",
        None,
    );
    assert!(other.verify_access_token(&token).is_err());
}

#[test]
fn verify_access_token_rejects_garbage() {
    assert!(client().verify_access_token("not-a-jwt").is_err());
}

#[test]
fn remove_participant_not_found_is_already_gone() {
    let error = twirp(TwirpErrorCode::NOT_FOUND, "participant does not exist");
    ignore_not_found(Err(error))
        .expect("leave must succeed when LiveKit already dropped the participant");
}

#[test]
fn remove_participant_room_not_found_is_already_gone() {
    let error = twirp(TwirpErrorCode::NOT_FOUND, "requested room does not exist");
    ignore_not_found(Err(error)).expect("leave must succeed when the LiveKit room is already gone");
}

#[test]
fn remove_participant_unavailable_still_fails() {
    let error = twirp(TwirpErrorCode::UNAVAILABLE, "overloaded");
    let message = ignore_not_found(Err(error))
        .expect_err("transient LiveKit failures must still surface")
        .to_string();
    assert_eq!(message, "twirp error: twirp error: unavailable: overloaded");
}

#[test]
fn receive_webhook_accepts_livekit_agent_participant_identity() {
    let event = receive_participant_joined(
        &client_with_transcription_agent("macro-transcriber"),
        "agent-AJ_CNFob6rwkHxK",
    )
    .expect("agent join must not fail webhook ingest");

    assert_eq!(event.event, "participant_joined");
    assert_eq!(event.room_name.as_deref(), Some("room-1"));
    assert_eq!(event.participant_identity, None);
}

#[test]
fn receive_webhook_parses_macro_user_participant_identity() {
    let event = receive_participant_joined(&client(), "macro|alice@example.com")
        .expect("user join must parse identity");

    assert_eq!(
        event
            .participant_identity
            .as_ref()
            .map(|identity| identity.as_ref()),
        Some("macro|alice@example.com")
    );
}

#[test]
fn receive_webhook_parses_bot_without_user_attendance() {
    let bot_id = bot_id::BotId::new_from_uuid(uuid::Uuid::from_u128(0xB07A));
    let event = receive_participant_joined(&client(), bot_id.into_storage_id().as_ref())
        .expect("bot join must parse identity");

    assert_eq!(event.bot_identity, Some(bot_id));
    assert!(event.participant_identity.is_none());
    assert!(event.guest_identity.is_none());
}

#[test]
fn receive_webhook_skips_configured_transcription_agent_name() {
    let event = receive_participant_joined(
        &client_with_transcription_agent("macro-transcriber"),
        "macro-transcriber",
    )
    .expect("configured agent name must not fail webhook ingest");

    assert_eq!(event.participant_identity, None);
}

#[tokio::test]
async fn guest_tokens_preserve_names_and_only_grant_the_room() {
    let client = client();
    let guest_id = crate::domain::meetings::GuestId::generate();
    let token = client
        .generate_guest_token("meeting-room", guest_id, "Ada")
        .await
        .unwrap();
    let verified = client.verify_access_token(&token).unwrap();
    assert_eq!(verified.identity, guest_id.to_string());
    assert_eq!(verified.room.as_deref(), Some("meeting-room"));
    let payload = token.split('.').nth(1).unwrap();
    let claims: serde_json::Value = serde_json::from_slice(
        &base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(payload)
            .unwrap(),
    )
    .unwrap();
    assert_eq!(claims["name"], "Ada");
    assert_eq!(claims["video"]["roomJoin"], true);
    assert_ne!(claims["video"]["roomAdmin"], true);
    let event = receive_participant_joined(&client, &guest_id.to_string()).unwrap();
    assert_eq!(event.guest_identity, Some(guest_id));
    assert_eq!(event.participant_identity, None);
}

fn receive_egress_ended(status: &str, size: &str) -> crate::domain::models::CallWebhookEvent {
    receive_egress_event("egress_ended", status, size)
}

fn receive_egress_event(
    event: &str,
    status: &str,
    size: &str,
) -> crate::domain::models::CallWebhookEvent {
    let body = serde_json::json!({
        "event": event,
        "id": "EV_egress",
        "createdAt": 1,
        "egressInfo": {
            "egressId": "EG_test",
            "status": status,
            "fileResults": [{
                "filename": "calls/call-1/recording.mp4",
                "size": size,
                "location": "https://bucket.example/calls/call-1/recording.mp4"
            }]
        }
    })
    .to_string();
    let token = sign_webhook(&body);
    client()
        .receive_webhook(&body, &token)
        .expect("egress webhook")
}

#[test]
fn receive_webhook_keeps_file_of_completed_egress() {
    for status in ["EGRESS_COMPLETE", "EGRESS_LIMIT_REACHED"] {
        let event = receive_egress_ended(status, "1024");
        assert_eq!(event.egress_id.as_deref(), Some("EG_test"));
        assert_eq!(
            event.file_url.as_deref(),
            Some("https://bucket.example/calls/call-1/recording.mp4"),
            "{status}"
        );
    }
}

#[test]
fn receive_webhook_drops_file_egress_never_uploaded() {
    for (status, size) in [
        ("EGRESS_FAILED", "0"),
        ("EGRESS_ABORTED", "0"),
        ("EGRESS_FAILED", "1024"),
        ("EGRESS_COMPLETE", "0"),
    ] {
        let event = receive_egress_ended(status, size);
        assert_eq!(event.egress_id.as_deref(), Some("EG_test"));
        assert_eq!(event.file_url, None, "{status} size {size}");
    }
}

#[test]
fn receive_webhook_ignores_planned_file_before_egress_ends() {
    for event in ["egress_started", "egress_updated"] {
        let event = receive_egress_event(event, "EGRESS_ACTIVE", "0");
        assert_eq!(event.egress_id.as_deref(), Some("EG_test"));
        assert_eq!(event.file_url, None);
    }
}

#[test]
fn stopping_an_ended_recorder_is_already_done() {
    assert!(is_egress_already_ended(&twirp(
        "failed_precondition",
        "egress not active"
    )));
    assert!(is_egress_already_ended(&twirp(
        "not_found",
        "egress not found"
    )));
    assert!(!is_egress_already_ended(&twirp("unavailable", "try again")));
}

#[test]
fn transcription_agents_come_from_their_jobs_and_the_room() {
    use livekit_protocol::{AgentDispatchState, Job, JobState};

    let job = |identity: &str| Job {
        state: Some(JobState {
            participant_identity: identity.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let dispatches = vec![AgentDispatch {
        id: "dispatch".to_string(),
        agent_name: "macro-transcriber".to_string(),
        state: Some(AgentDispatchState {
            jobs: vec![job("agent-job-1"), job("")],
            ..Default::default()
        }),
        ..Default::default()
    }];
    let participant = |identity: &str, kind: participant_info::Kind| ParticipantInfo {
        identity: identity.to_string(),
        kind: kind as i32,
        ..Default::default()
    };
    let participants = vec![
        participant("macro|person@example.com", participant_info::Kind::Standard),
        participant("agent-job-1", participant_info::Kind::Agent),
        participant("agent-job-2", participant_info::Kind::Agent),
    ];

    assert_eq!(
        transcription_agent_identities(&dispatches, &participants),
        BTreeSet::from(["agent-job-1".to_string(), "agent-job-2".to_string()])
    );
}

#[test]
fn a_resumed_room_says_it_records_again_and_whether_to_ask_consent() {
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&recording_resumed_room_metadata(true)).unwrap(),
        serde_json::json!({ "recordingStopped": false, "consentRequired": true })
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&recording_resumed_room_metadata(false)).unwrap(),
        serde_json::json!({ "recordingStopped": false, "consentRequired": false })
    );
}

#[test]
fn a_stopped_room_says_whether_a_failed_resume_stopped_it() {
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&recording_stopped_room_metadata(false)).unwrap(),
        serde_json::json!({ "recordingStopped": true, "resumeFailed": false })
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&recording_stopped_room_metadata(true)).unwrap(),
        serde_json::json!({ "recordingStopped": true, "resumeFailed": true })
    );
}

#[test]
fn a_discarded_room_says_it_stopped_and_kept_nothing() {
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(RECORDING_DISCARDED_ROOM_METADATA).unwrap(),
        serde_json::json!({ "recordingStopped": true, "recordingDiscarded": true })
    );
}
