use super::*;
use crate::domain::ports::{RecordingDownload, RecordingStorage};
use futures::StreamExt;

struct FakeRecordingStorage {
    chunks: Option<Vec<Vec<u8>>>,
}

impl RecordingStorage for FakeRecordingStorage {
    async fn open_recording(
        &self,
        recording_key: &str,
    ) -> anyhow::Result<Option<RecordingDownload>> {
        assert_eq!(recording_key, "recording.mp4");
        Ok(self.chunks.as_ref().map(|chunks| RecordingDownload {
            content_type: "video/mp4".to_string(),
            content_length: chunks.iter().map(|chunk| chunk.len() as u64).sum(),
            chunks: Box::pin(futures::stream::iter(chunks.clone().into_iter().map(Ok))),
        }))
    }

    async fn presign_recording_url(&self, _: &str) -> anyhow::Result<String> {
        unreachable!()
    }

    async fn presign_recording_preview_url(&self, _: &str) -> anyhow::Result<String> {
        unreachable!()
    }

    async fn delete_recording(&self, _: &str) -> anyhow::Result<()> {
        unreachable!()
    }

    async fn delete_recording_preview(&self, _: &str) -> anyhow::Result<()> {
        unreachable!()
    }
}

fn recording_service(key: Option<&str>, chunks: Option<Vec<Vec<u8>>>) -> impl CallService {
    let mut record = call_record_for_mutation();
    record.channel_id = None;
    record.recording_key = key.map(str::to_string);

    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(record)) })
        });

    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo,
        MockRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        FakeRecordingStorage { chunks },
        "wss://example.com",
    );
    service
}

#[tokio::test]
async fn download_streams_recording_chunks() {
    let recording = recording_service(Some("recording.mp4"), Some(vec![vec![1, 2], vec![3, 4, 5]]))
        .get_call_recording(reader_receipt())
        .await
        .unwrap();

    assert_eq!(recording.content_type, "video/mp4");
    assert_eq!(recording.content_length, 5);
    assert_eq!(
        recording
            .chunks
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<anyhow::Result<Vec<_>>>()
            .unwrap(),
        vec![vec![1, 2], vec![3, 4, 5]]
    );
}

#[tokio::test]
async fn download_returns_not_found_without_recording() {
    let result = recording_service(None, None)
        .get_call_recording(reader_receipt())
        .await;
    assert!(matches!(result, Err(CallError::NotFound(_))));
}

#[tokio::test]
async fn download_returns_not_found_when_object_is_missing() {
    let result = recording_service(Some("recording.mp4"), None)
        .get_call_recording(reader_receipt())
        .await;
    assert!(matches!(result, Err(CallError::NotFound(_))));
}

const RECORDING_OFF: CallRecordingSettings = CallRecordingSettings {
    recording_enabled: false,
    require_consent: true,
};

const RECORDING_ASKING_CONSENT: CallRecordingSettings = CallRecordingSettings {
    recording_enabled: true,
    require_consent: true,
};

fn egress_config() -> EgressS3Config {
    EgressS3Config {
        bucket: "recordings".to_string(),
        region: "us-east-1".to_string(),
        access_key: "access-key".to_string(),
        secret: "secret".to_string(),
    }
}

#[tokio::test]
async fn a_call_whose_owner_turned_recording_off_starts_no_recorder_or_transcription() {
    let repo = MockCallRepository::new();
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_dispatch_transcription_agent().never();
    rtc.expect_start_room_composite_egress().never();

    super::super::recording::start_recording_and_transcription(
        &repo,
        &rtc,
        &started_event_call(STARTED_EVENT_CREATOR),
        Some(&egress_config()),
        RECORDING_OFF,
    )
    .await;
}

#[tokio::test]
async fn a_recorded_call_starts_its_recorder_and_transcription() {
    let call = started_event_call(STARTED_EVENT_CREATOR);
    let mut repo = MockCallRepository::new();
    repo.expect_attach_meeting_recording()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(true) }));
    let active = call.clone();
    repo.expect_get_call_by_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_dispatch_transcription_agent()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    rtc.expect_start_room_composite_egress()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok("egress".to_string()) }));
    rtc.expect_stop_egress().never();

    super::super::recording::start_recording_and_transcription(
        &repo,
        &rtc,
        &call,
        Some(&egress_config()),
        CallRecordingSettings::default(),
    )
    .await;
}

#[tokio::test]
async fn a_call_started_with_recording_off_keeps_that_choice_and_says_it_is_not_recorded() {
    let broker = RecordingEventBroker::default();
    let repo = mock_get_or_create_repo_for_owner(
        GetOrCreateScenario::CreatorWins,
        started_event_call(STARTED_EVENT_CREATOR),
        Arc::default(),
        RECORDING_OFF,
    );
    // The recorder is configured: only the owner's choice keeps it off.
    let service = build_get_or_create_service(repo, StubConnectionService, broker.clone(), true);

    let response = service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await
        .unwrap();

    assert!(response.started);
    assert!(!response.recording_enabled);
    assert!(!response.consent_required);
    let started = broker
        .events()
        .into_iter()
        .find(|event| event.envelope["event_type"] == "call.started")
        .expect("a started event");
    assert_eq!(started.envelope["metadata"]["recording_enabled"], false);
}

/// What a join answers about the recording: whether the call is recorded,
/// and whether this participant must agree before publishing.
async fn join_existing_call(
    created_by: &str,
    joiner: &'static str,
    owner_recording: CallRecordingSettings,
) -> (bool, bool) {
    let repo = mock_get_or_create_repo_for_owner(
        GetOrCreateScenario::ExistingCall,
        started_event_call(created_by),
        Arc::default(),
        owner_recording,
    );
    let service = build_get_or_create_service(
        repo,
        StubConnectionService,
        RecordingEventBroker::default(),
        true,
    );
    let response = service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user(joiner))
        .await
        .unwrap();
    (response.recording_enabled, response.consent_required)
}

#[tokio::test]
async fn participants_must_agree_before_publishing_when_the_owner_asks() {
    assert_eq!(
        join_existing_call(
            STARTED_EVENT_CREATOR,
            "requester@example.com",
            RECORDING_ASKING_CONSENT
        )
        .await,
        (true, true)
    );
}

#[tokio::test]
async fn the_owner_is_never_asked_to_agree_to_their_own_recording() {
    assert_eq!(
        join_existing_call(
            "macro|requester@example.com",
            "requester@example.com",
            RECORDING_ASKING_CONSENT
        )
        .await,
        (true, false)
    );
}

#[tokio::test]
async fn a_recorded_call_that_does_not_ask_still_says_it_is_recorded() {
    assert_eq!(
        join_existing_call(
            STARTED_EVENT_CREATOR,
            "requester@example.com",
            CallRecordingSettings::default()
        )
        .await,
        (true, false)
    );
}

#[tokio::test]
async fn nobody_is_asked_about_a_call_that_is_not_recorded() {
    // The owner's consent choice is kept but does nothing while recording is off.
    assert_eq!(
        join_existing_call(
            STARTED_EVENT_CREATOR,
            "requester@example.com",
            RECORDING_OFF
        )
        .await,
        (false, false)
    );
}
