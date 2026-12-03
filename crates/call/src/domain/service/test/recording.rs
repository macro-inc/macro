use super::*;
use crate::domain::models::StoppedCallRecording;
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
    repo.expect_get_call_recording()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(CallRecordingSettings::default().into())) }));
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

// ---------------------------------------------------------------------------
// Stopping a live call's recording
// ---------------------------------------------------------------------------

const STOP_EGRESS: &str = "stop-egress";
const STOP_PARTICIPANT: &str = "macro|participant@example.com";

fn stopped_at() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-07-27T18:03:00Z")
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

fn stopped(recording: CallRecordingSettings) -> CallRecordingState {
    CallRecordingState {
        settings: recording,
        stopped_at: Some(stopped_at()),
    }
}

/// A live call owned by [`STARTED_EVENT_CREATOR`], recorded as `recording`
/// says, with [`STOP_PARTICIPANT`] in it.
fn stop_repo(recording: CallRecordingState) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id().returning(|call_id| {
        assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
        let mut call = started_event_call(STARTED_EVENT_CREATOR);
        call.egress_id = Some(STOP_EGRESS.to_string());
        Box::pin(async move { Ok(Some(call)) })
    });
    repo.expect_get_call_recording()
        .returning(move |_| Box::pin(async move { Ok(Some(recording)) }));
    repo.expect_get_participants().returning(|call_id| {
        let call_id = *call_id;
        Box::pin(async move {
            Ok(vec![CallParticipant {
                call_id,
                user_id: STOP_PARTICIPANT.to_string(),
                joined_at: started_event_timestamp(),
            }])
        })
    });
    repo
}

fn expect_marked_stopped(repo: &mut MockCallRepository) {
    repo.expect_mark_recording_stopped()
        .times(1)
        .returning(|call_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            Box::pin(async {
                Ok(Some(StoppedCallRecording {
                    stopped_at: stopped_at(),
                    egress_id: Some(STOP_EGRESS.to_string()),
                }))
            })
        });
}

/// An RTC client that expects the recorder and the transcription agent of
/// the started call's room to be stopped once, and the room told.
fn stopping_rtc() -> MockCallRtcClient {
    let room = STARTED_EVENT_CHANNEL_ID.to_string();
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_stop_egress().times(1).returning(|egress_id| {
        assert_eq!(egress_id, STOP_EGRESS);
        Box::pin(async { Ok(()) })
    });
    let transcription_room = room.clone();
    rtc.expect_stop_transcription()
        .times(1)
        .returning(move |room_name| {
            assert_eq!(room_name, transcription_room);
            Box::pin(async { Ok(()) })
        });
    rtc.expect_announce_recording_stopped()
        .times(1)
        .returning(move |room_name| {
            assert_eq!(room_name, room);
            Box::pin(async { Ok(()) })
        });
    rtc.expect_dispatch_transcription_agent().never();
    rtc
}

fn stop_service(
    repo: MockCallRepository,
    rtc: MockCallRtcClient,
    connection: RecordingConnectionService,
) -> impl CallService {
    let service: BaseWebhookCallService<RecordingConnectionService> = CallServiceImpl::new(
        repo,
        rtc,
        connection,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service
}

#[tokio::test]
async fn the_owner_stops_the_recorder_and_transcription_and_everyone_is_told() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    expect_marked_stopped(&mut repo);
    let connection = RecordingConnectionService::default();
    let service = stop_service(repo, stopping_rtc(), connection.clone());

    let stopped = service
        .stop_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("the owner stops the recording");

    assert_eq!(stopped.call_id, STARTED_EVENT_CALL_ID);
    assert_eq!(stopped.stopped_at, stopped_at());
    let messages = connection.messages();
    let [message] = messages.as_slice() else {
        panic!("expected one participant event")
    };
    assert_eq!(message.message_type, "call_recording_stopped");
    assert_eq!(message.users, vec![STOP_PARTICIPANT.to_string()]);
    assert_eq!(
        message.message,
        json!({
            "call_id": STARTED_EVENT_CALL_ID,
            "channel_id": STARTED_EVENT_CHANNEL_ID,
            "stopped_at": stopped_at(),
        })
    );
}

#[tokio::test]
async fn stopping_again_answers_with_the_first_stop_and_redoes_the_steps() {
    // A retry after a failed step must finish it; LiveKit treats stopping an
    // ended recorder or a missing agent as done.
    let mut repo = stop_repo(stopped(CallRecordingSettings::default()));
    expect_marked_stopped(&mut repo);
    let service = stop_service(repo, stopping_rtc(), RecordingConnectionService::default());

    let stopped = service
        .stop_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("a second stop succeeds");

    assert_eq!(stopped.stopped_at, stopped_at());
}

#[tokio::test]
async fn only_the_owner_may_stop_the_recording() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    repo.expect_mark_recording_stopped().never();
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_stop_egress().never();
    rtc.expect_stop_transcription().never();
    rtc.expect_announce_recording_stopped().never();
    let connection = RecordingConnectionService::default();
    let service = stop_service(repo, rtc, connection.clone());

    let result = service
        .stop_call_recording(user("participant@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Forbidden(_))));
    assert!(connection.messages().is_empty());
}

#[tokio::test]
async fn an_unrecorded_call_has_nothing_to_stop() {
    let mut repo = stop_repo(RECORDING_OFF.into());
    repo.expect_mark_recording_stopped().never();
    let service = stop_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
    );

    let result = service
        .stop_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Conflict(_))));
}

#[tokio::test]
async fn an_ended_call_has_nothing_to_stop() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_mark_recording_stopped().never();
    let service = stop_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
    );

    let result = service
        .stop_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::NotFound(_))));
}

#[tokio::test]
async fn a_recorder_that_would_not_stop_is_not_reported_as_stopped() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    expect_marked_stopped(&mut repo);
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_stop_egress()
        .times(1)
        .returning(|_| Box::pin(async { Err(anyhow::anyhow!("egress unavailable")) }));
    rtc.expect_stop_transcription()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    rtc.expect_announce_recording_stopped().never();
    let connection = RecordingConnectionService::default();
    let service = stop_service(repo, rtc, connection.clone());

    let result = service
        .stop_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Internal(_))));
    assert!(connection.messages().is_empty());
}

#[tokio::test]
async fn an_agent_dispatched_while_the_owner_stopped_is_taken_out_again() {
    let call = started_event_call(STARTED_EVENT_CREATOR);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_recording()
        .returning(|_| Box::pin(async { Ok(Some(stopped(CallRecordingSettings::default()))) }));
    // The recorder started too, but stopping refuses to attach it.
    repo.expect_attach_meeting_recording()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_dispatch_transcription_agent()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    let room = call.room_name.clone();
    rtc.expect_stop_transcription()
        .times(1)
        .returning(move |room_name| {
            assert_eq!(room_name, room);
            Box::pin(async { Ok(()) })
        });
    rtc.expect_start_room_composite_egress()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok("late-egress".to_string()) }));
    rtc.expect_stop_egress().times(1).returning(|egress_id| {
        assert_eq!(egress_id, "late-egress");
        Box::pin(async { Ok(()) })
    });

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
async fn joining_a_call_whose_recording_stopped_starts_no_agent_and_asks_no_consent() {
    let repo = mock_get_or_create_repo_with_recording(
        GetOrCreateScenario::ExistingCall,
        started_event_call(STARTED_EVENT_CREATOR),
        Arc::default(),
        RECORDING_ASKING_CONSENT,
        stopped(RECORDING_ASKING_CONSENT),
    );
    let rtc = MockRtcClient::new();
    let dispatched = rtc.dispatched.clone();
    let service = build_get_or_create_service_with_rtc(
        repo,
        rtc,
        StubConnectionService,
        RecordingEventBroker::default(),
        true,
    );

    let joined = service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await
        .unwrap();

    assert!(!joined.recording_enabled);
    assert!(!joined.can_stop_recording);
    assert!(
        !joined.consent_required,
        "nobody is asked to agree once the recording stopped"
    );
    assert!(dispatched.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_owner_joining_a_recorded_call_may_stop_it_and_others_may_not() {
    for (joiner, can_stop) in [
        ("creator@example.com", true),
        ("requester@example.com", false),
    ] {
        let repo = mock_get_or_create_repo_for_owner(
            GetOrCreateScenario::ExistingCall,
            started_event_call(STARTED_EVENT_CREATOR),
            Arc::default(),
            CallRecordingSettings::default(),
        );
        let service = build_get_or_create_service(
            repo,
            StubConnectionService,
            RecordingEventBroker::default(),
            true,
        );
        let joined = service
            .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user(joiner))
            .await
            .unwrap();
        assert!(joined.recording_enabled);
        assert_eq!(joined.can_stop_recording, can_stop, "{joiner}");
    }
}

fn transcript_segment(
    ended_at: Option<DateTime<Utc>>,
) -> crate::domain::models::TranscriptSegmentRequest {
    serde_json::from_value(json!({
        "segmentId": Uuid::now_v7().to_string(),
        "speakerId": STOP_PARTICIPANT,
        "content": "hello",
        "startedAt": stopped_at() - chrono::Duration::seconds(5),
        "endedAt": ended_at,
        "isFinal": true,
    }))
    .expect("valid segment")
}

async fn ingest_after_stop(ended_at: Option<DateTime<Utc>>) -> usize {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .returning(|_| Box::pin(async { Ok(Some(started_event_call(STARTED_EVENT_CREATOR))) }));
    repo.expect_get_call_recording()
        .returning(|_| Box::pin(async { Ok(Some(stopped(CallRecordingSettings::default()))) }));
    let stored = Arc::new(AtomicUsize::new(0));
    let counter = stored.clone();
    repo.expect_create_transcript_segment()
        .returning(move |_, _, _| {
            counter.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        });
    let service = stop_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
    );
    service
        .ingest_transcript_segment(&STARTED_EVENT_CHANNEL_ID, transcript_segment(ended_at))
        .await
        .expect("ingest succeeds");
    stored.load(Ordering::SeqCst)
}

#[tokio::test]
async fn transcript_said_before_the_stop_is_kept_and_after_it_is_dropped() {
    assert_eq!(ingest_after_stop(Some(stopped_at())).await, 1);
    assert_eq!(
        ingest_after_stop(Some(stopped_at() + chrono::Duration::seconds(1))).await,
        0
    );
    // A segment with no end arrives now, long after the stop.
    assert_eq!(ingest_after_stop(None).await, 0);
}

#[test]
fn a_stopped_recording_keeps_what_it_recorded_and_announces_nothing_more() {
    let state = stopped(RECORDING_ASKING_CONSENT);
    assert!(!state.is_recording());
    assert!(!state.asks_consent());
    assert!(state.transcribes(stopped_at()));
    assert!(!state.transcribes(stopped_at() + chrono::Duration::milliseconds(1)));
    let live = CallRecordingState::from(RECORDING_ASKING_CONSENT);
    assert!(live.is_recording());
    assert!(live.asks_consent());
    assert!(live.transcribes(stopped_at()));
}

#[tokio::test]
async fn archiving_a_call_whose_recorder_already_finished_says_its_recording_is_ready() {
    let broker = RecordingEventBroker::default();
    let service: BaseWebhookCallService<StubConnectionService> = CallServiceImpl::new(
        MockCallRepository::new(),
        MockCallRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    let service = service.with_event_broker(broker.clone());
    let mut archived =
        archived_call_for_event(ARCHIVED_EVENT_CREATOR, &[ARCHIVED_EVENT_CREATOR], true);
    archived.recording_ready = true;

    service.publish_archived_call_event(
        &archived,
        crate::domain::events::CallArchiveReason::LastParticipantLeft,
    );

    let types: Vec<_> = broker
        .events()
        .into_iter()
        .map(|event| event.envelope["event_type"].clone())
        .collect();
    assert_eq!(
        types,
        vec![json!("call.record_archived"), json!("call.recording_ready")]
    );
}

fn stopped_summarized_record() -> CallRecord {
    let mut record = summarized_call_record(None);
    record.recording_stopped_at = Some(stopped_at());
    record
}

#[tokio::test]
async fn a_call_whose_recording_stopped_is_still_summarized_from_its_transcript() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_enhanced_call_record_transcripts()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(stopped_summarized_record())) }));
    repo.expect_insert_call_summary()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(true) }));
    repo.expect_set_custom_name_if_null()
        .returning(|_, _| Box::pin(async { Ok(true) }));
    let summarizer = StubCallSummarizer::new(
        Some(SUMMARIZED_EVENT_SUMMARY),
        GeneratedNameResult::Generated,
    );
    let calls = summarizer.summary_calls.clone();
    let service = build_summarization_service(repo, summarizer, RecordingEventBroker::default());

    service
        .summarize_call(&SUMMARIZED_EVENT_CALL_ID)
        .await
        .expect("summarization succeeds");

    assert_eq!(calls.load(Ordering::SeqCst), 1);
}
