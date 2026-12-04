use super::*;
use crate::domain::models::{
    CallRecordingPart, CallRecordingResumed, DiscardedCallRecording, DiscardedPartFiles,
    RecordingPartFile, RecordingPartStarted, RecordingPeriod, ResumedCallRecording,
    StoppedCallRecording,
};
use crate::domain::ports::{RecordingDownload, RecordingStorage};
use futures::StreamExt;
use std::sync::atomic::AtomicBool;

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
        .get_call_recording(reader_receipt(), None)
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
        .get_call_recording(reader_receipt(), None)
        .await;
    assert!(matches!(result, Err(CallError::NotFound(_))));
}

#[tokio::test]
async fn download_returns_not_found_when_object_is_missing() {
    let result = recording_service(Some("recording.mp4"), None)
        .get_call_recording(reader_receipt(), None)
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
    repo.expect_claim_recording_change()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(change_until())) }));
    repo.expect_release_recording_change()
        .times(1)
        .returning(|_, until| {
            assert_eq!(until, change_until());
            Box::pin(async { Ok(()) })
        });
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
        discarded_at: None,
        periods: Vec::new(),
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
    repo.expect_get_call_recording().returning(move |_| {
        let recording = recording.clone();
        Box::pin(async move { Ok(Some(recording)) })
    });
    allow_recording_change(&mut repo);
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

fn change_until() -> DateTime<Utc> {
    stopped_at() + chrono::Duration::seconds(30)
}

/// Let each stop or resume hold the call's recording, and see it let go.
fn allow_recording_change(repo: &mut MockCallRepository) {
    repo.expect_claim_recording_change().returning(|call_id| {
        assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
        Box::pin(async { Ok(Some(change_until())) })
    });
    repo.expect_release_recording_change()
        .returning(|_, until| {
            assert_eq!(until, change_until());
            Box::pin(async { Ok(()) })
        });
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

/// Start a recorded call's media while its recording is as `state` says,
/// or held by a stop or resume when `None`. Answers how many agents were
/// dispatched and stopped.
async fn first_agent_with(state: Option<CallRecordingState>) -> (usize, usize) {
    let call = started_event_call(STARTED_EVENT_CREATOR);
    let mut repo = MockCallRepository::new();
    let held = state.is_none();
    repo.expect_claim_recording_change()
        .times(1)
        .returning(move |_| {
            let claimed = (!held).then(change_until);
            Box::pin(async move { Ok(claimed) })
        });
    repo.expect_release_recording_change()
        .times(usize::from(!held))
        .returning(|_, _| Box::pin(async { Ok(()) }));
    repo.expect_get_call_recording().returning(move |_| {
        let state = state.clone();
        Box::pin(async move { Ok(state) })
    });
    // The recorder of part 0 starts too, but a stop refuses to attach it.
    repo.expect_attach_meeting_recording()
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let dispatched = Arc::new(AtomicUsize::new(0));
    let stopped = Arc::new(AtomicUsize::new(0));
    let mut rtc = MockCallRtcClient::new();
    let dispatches = dispatched.clone();
    rtc.expect_dispatch_transcription_agent()
        .returning(move |_| {
            dispatches.fetch_add(1, Ordering::SeqCst);
            Box::pin(async { Ok(()) })
        });
    let stops = stopped.clone();
    rtc.expect_stop_transcription().returning(move |_| {
        stops.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    });
    rtc.expect_start_room_composite_egress()
        .returning(|_, _| Box::pin(async { Ok("late-egress".to_string()) }));
    rtc.expect_stop_egress()
        .returning(|_| Box::pin(async { Ok(()) }));

    super::super::recording::start_recording_and_transcription(
        &repo,
        &rtc,
        &call,
        Some(&egress_config()),
        CallRecordingSettings::default(),
    )
    .await;
    (
        dispatched.load(Ordering::SeqCst),
        stopped.load(Ordering::SeqCst),
    )
}

#[tokio::test]
async fn a_call_whose_owner_stopped_it_before_its_first_agent_gets_none() {
    assert_eq!(
        first_agent_with(Some(stopped(CallRecordingSettings::default()))).await,
        (0, 0)
    );
}

#[tokio::test]
async fn a_call_stopped_and_resumed_before_its_first_agent_keeps_only_the_resumes_agent() {
    // The resume dispatched its own agent; a second would transcribe
    // everything twice.
    assert_eq!(
        first_agent_with(Some(resumed(CallRecordingSettings::default()))).await,
        (0, 0)
    );
}

#[tokio::test]
async fn a_stop_or_resume_under_way_decides_the_first_agent() {
    assert_eq!(first_agent_with(None).await, (0, 0));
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
    let said_from = stopped_at() - chrono::Duration::seconds(5);
    assert!(state.transcribes(said_from, stopped_at()));
    assert!(!state.transcribes(said_from, stopped_at() + chrono::Duration::milliseconds(1)));
    let live = CallRecordingState::from(RECORDING_ASKING_CONSENT);
    assert!(live.is_recording());
    assert!(live.asks_consent());
    assert!(live.transcribes(said_from, stopped_at()));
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

// ---------------------------------------------------------------------------
// Resuming a stopped recording
// ---------------------------------------------------------------------------

const RESUME_EGRESS: &str = "resume-egress";

fn resumed_at() -> DateTime<Utc> {
    stopped_at() + chrono::Duration::minutes(2)
}

/// A recording stopped once: part 0 from the call's start to the stop.
fn stopped_once(recording: CallRecordingSettings) -> CallRecordingState {
    CallRecordingState {
        settings: recording,
        stopped_at: Some(stopped_at()),
        discarded_at: None,
        periods: vec![RecordingPeriod {
            started_at: started_event_timestamp(),
            stopped_at: Some(stopped_at()),
        }],
    }
}

/// The same recording after a resume: part 1 records from `resumed_at`.
fn resumed(recording: CallRecordingSettings) -> CallRecordingState {
    let mut state = stopped_once(recording);
    state.stopped_at = None;
    state.periods.push(RecordingPeriod {
        started_at: resumed_at(),
        stopped_at: None,
    });
    state
}

fn part_one(egress_id: Option<&str>) -> RecordingPartStarted {
    RecordingPartStarted {
        part_index: 1,
        started_at: resumed_at(),
        egress_id: egress_id.map(str::to_string),
    }
}

fn expect_resumed(repo: &mut MockCallRepository, answer: ResumedCallRecording) {
    repo.expect_resume_recording()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(answer)) })
        });
}

/// An RTC client that logs, in order, what the resume did to the started
/// call's room: `announce:<consent>`, `egress`, `agent`, `stop-egress`,
/// `stop-agent`, `announce-stopped`. The step `failing` names (`announce`,
/// `egress` or `agent`) fails the first time it runs.
fn resuming_rtc(log: Arc<Mutex<Vec<String>>>, failing: Option<&'static str>) -> MockCallRtcClient {
    let room = STARTED_EVENT_CHANNEL_ID.to_string();
    let failed = Arc::new(AtomicBool::new(false));
    let fails = move |step: &str| failing == Some(step) && !failed.swap(true, Ordering::SeqCst);
    let mut rtc = MockCallRtcClient::new();
    let (announce_log, announce_room, announce_fails) = (log.clone(), room.clone(), fails.clone());
    rtc.expect_announce_recording_resumed()
        .returning(move |room_name, consent_required| {
            assert_eq!(room_name, announce_room);
            announce_log
                .lock()
                .unwrap()
                .push(format!("announce:{consent_required}"));
            let fail = announce_fails("announce");
            Box::pin(async move {
                if fail {
                    return Err(anyhow::anyhow!("room unavailable"));
                }
                Ok(())
            })
        });
    let (egress_log, egress_fails) = (log.clone(), fails.clone());
    rtc.expect_start_room_composite_egress()
        .returning(move |_, _| {
            egress_log.lock().unwrap().push("egress".to_string());
            let fail = egress_fails("egress");
            Box::pin(async move {
                if fail {
                    return Err(anyhow::anyhow!("egress unavailable"));
                }
                Ok(RESUME_EGRESS.to_string())
            })
        });
    let (agent_log, agent_room) = (log.clone(), room.clone());
    rtc.expect_dispatch_transcription_agent()
        .returning(move |room_name| {
            assert_eq!(room_name, agent_room);
            agent_log.lock().unwrap().push("agent".to_string());
            let fail = fails("agent");
            Box::pin(async move {
                if fail {
                    return Err(anyhow::anyhow!("agent dispatch unavailable"));
                }
                Ok(())
            })
        });
    let stop_log = log.clone();
    rtc.expect_stop_egress().returning(move |egress_id| {
        stop_log
            .lock()
            .unwrap()
            .push(format!("stop-egress:{egress_id}"));
        Box::pin(async { Ok(()) })
    });
    let agent_stop_log = log.clone();
    rtc.expect_stop_transcription().returning(move |_| {
        agent_stop_log
            .lock()
            .unwrap()
            .push("stop-agent".to_string());
        Box::pin(async { Ok(()) })
    });
    rtc.expect_announce_recording_stopped()
        .returning(move |room_name| {
            assert_eq!(room_name, room);
            log.lock().unwrap().push("announce-stopped".to_string());
            Box::pin(async { Ok(()) })
        });
    rtc
}

fn resume_service(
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
    )
    .with_egress(egress_config());
    service
}

#[tokio::test]
async fn the_owner_resumes_and_everyone_is_told_before_the_recorder_and_agent_start() {
    let mut repo = stop_repo(stopped_once(RECORDING_ASKING_CONSENT));
    expect_resumed(&mut repo, ResumedCallRecording::Resumed(part_one(None)));
    repo.expect_attach_recording_part()
        .times(1)
        .returning(|call_id, part_index, egress_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            assert_eq!(part_index, 1);
            assert_eq!(egress_id, RESUME_EGRESS);
            Box::pin(async { Ok(true) })
        });
    let log = Arc::new(Mutex::new(Vec::new()));
    let connection = RecordingConnectionService::default();
    let service = resume_service(repo, resuming_rtc(log.clone(), None), connection.clone());

    let resumed = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("the owner resumes the recording");

    assert_eq!(resumed.call_id, STARTED_EVENT_CALL_ID);
    assert_eq!(resumed.resumed_at, resumed_at());
    let log = log.lock().unwrap().clone();
    assert_eq!(
        log.first().map(String::as_str),
        Some("announce:true"),
        "the room hears of the resume, and whether to ask consent again, first: {log:?}"
    );
    assert!(log.contains(&"egress".to_string()), "{log:?}");
    assert!(log.contains(&"agent".to_string()), "{log:?}");
    assert!(!log.iter().any(|step| step.starts_with("stop")), "{log:?}");
    let messages = connection.messages();
    let [message] = messages.as_slice() else {
        panic!("expected one participant event")
    };
    assert_eq!(message.message_type, "call_recording_resumed");
    assert_eq!(message.users, vec![STOP_PARTICIPANT.to_string()]);
    assert_eq!(
        message.message,
        json!({
            "call_id": STARTED_EVENT_CALL_ID,
            "channel_id": STARTED_EVENT_CHANNEL_ID,
            "resumed_at": resumed_at(),
            "consent_required": true,
        })
    );
}

#[tokio::test]
async fn a_call_that_does_not_ask_consent_resumes_without_asking() {
    let mut repo = stop_repo(stopped_once(CallRecordingSettings::default()));
    expect_resumed(&mut repo, ResumedCallRecording::Resumed(part_one(None)));
    repo.expect_attach_recording_part()
        .returning(|_, _, _| Box::pin(async { Ok(true) }));
    let log = Arc::new(Mutex::new(Vec::new()));
    let service = resume_service(
        repo,
        resuming_rtc(log.clone(), None),
        RecordingConnectionService::default(),
    );

    service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("resumed");

    assert_eq!(log.lock().unwrap()[0], "announce:false");
}

#[tokio::test]
async fn resuming_again_answers_with_the_same_resume_and_starts_nothing_new() {
    let mut repo = stop_repo(resumed(CallRecordingSettings::default()));
    expect_resumed(
        &mut repo,
        ResumedCallRecording::AlreadyRecording(part_one(Some(RESUME_EGRESS))),
    );
    repo.expect_attach_recording_part().never();
    let log = Arc::new(Mutex::new(Vec::new()));
    let service = resume_service(
        repo,
        resuming_rtc(log.clone(), None),
        RecordingConnectionService::default(),
    );

    let resumed = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("a second resume succeeds");

    assert_eq!(resumed.resumed_at, resumed_at());
    // Announced again, in case the first announcement was lost.
    assert_eq!(*log.lock().unwrap(), vec!["announce:false".to_string()]);
}

#[tokio::test]
async fn a_retry_after_a_resume_that_started_no_recorder_starts_it_and_one_agent() {
    let mut repo = stop_repo(resumed(CallRecordingSettings::default()));
    expect_resumed(
        &mut repo,
        ResumedCallRecording::AlreadyRecording(part_one(None)),
    );
    repo.expect_attach_recording_part()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(true) }));
    let log = Arc::new(Mutex::new(Vec::new()));
    let service = resume_service(
        repo,
        resuming_rtc(log.clone(), None),
        RecordingConnectionService::default(),
    );

    service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("the retry succeeds");

    let log = log.lock().unwrap().clone();
    let agent_steps: Vec<_> = log
        .iter()
        .filter(|step| step.contains("agent"))
        .cloned()
        .collect();
    assert_eq!(
        agent_steps,
        vec!["stop-agent".to_string(), "agent".to_string()],
        "an agent the first ask left behind is replaced, not doubled"
    );
    assert!(log.contains(&"egress".to_string()));
}

#[tokio::test]
async fn a_recorder_for_a_part_that_stopped_first_is_stopped_not_attached() {
    let mut repo = stop_repo(stopped_once(CallRecordingSettings::default()));
    expect_resumed(&mut repo, ResumedCallRecording::Resumed(part_one(None)));
    repo.expect_attach_recording_part()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(false) }));
    let log = Arc::new(Mutex::new(Vec::new()));
    let service = resume_service(
        repo,
        resuming_rtc(log.clone(), None),
        RecordingConnectionService::default(),
    );

    service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("the resume answers");

    assert!(
        log.lock()
            .unwrap()
            .contains(&format!("stop-egress:{RESUME_EGRESS}"))
    );
}

/// When a resume fails: what the room saw, what the participants were told,
/// and what a second resume answered.
struct FailedResume {
    first: Result<CallRecordingResumed, CallError>,
    second: Result<CallRecordingResumed, CallError>,
    log: Vec<String>,
    events: Vec<String>,
}

/// Resume a stopped call whose `failing` step fails the first time, then
/// resume it again. The stop that puts the call back finds the recorder
/// `egress_at_stop` attached to the part the failed resume opened.
async fn resume_failing_once(
    failing: &'static str,
    egress_at_stop: Option<&'static str>,
) -> FailedResume {
    let mut repo = stop_repo(stopped_once(CallRecordingSettings::default()));
    let resumes = AtomicUsize::new(0);
    repo.expect_resume_recording()
        .times(2)
        .returning(move |call_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            let part = match resumes.fetch_add(1, Ordering::SeqCst) {
                0 => part_one(None),
                _ => RecordingPartStarted {
                    part_index: 2,
                    started_at: resumed_at() + chrono::Duration::minutes(1),
                    egress_id: None,
                },
            };
            Box::pin(async move { Ok(Some(ResumedCallRecording::Resumed(part))) })
        });
    repo.expect_mark_recording_stopped()
        .times(1)
        .returning(move |call_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            Box::pin(async move {
                Ok(Some(StoppedCallRecording {
                    stopped_at: resumed_at(),
                    egress_id: egress_at_stop.map(str::to_string),
                }))
            })
        });
    let attached = Arc::new(Mutex::new(Vec::new()));
    let attached_parts = attached.clone();
    repo.expect_attach_recording_part()
        .returning(move |_, part_index, _| {
            attached_parts.lock().unwrap().push(part_index);
            Box::pin(async { Ok(true) })
        });
    let log = Arc::new(Mutex::new(Vec::new()));
    let connection = RecordingConnectionService::default();
    let service = resume_service(
        repo,
        resuming_rtc(log.clone(), Some(failing)),
        connection.clone(),
    );

    let first = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;
    let second = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(
        attached.lock().unwrap().ends_with(&[2]),
        "the second resume attaches its recorder to its own part"
    );
    let log = log.lock().unwrap().clone();
    let events = connection
        .messages()
        .into_iter()
        .map(|message| message.message_type)
        .collect();
    FailedResume {
        first,
        second,
        log,
        events,
    }
}

#[tokio::test]
async fn a_resume_whose_recorder_fails_puts_the_call_back_to_stopped() {
    let resume = resume_failing_once("egress", None).await;

    assert!(matches!(resume.first, Err(CallError::Internal(_))));
    assert_eq!(
        resume.log[..5],
        [
            "announce:false",
            "egress",
            "agent",
            "stop-agent",
            "announce-stopped"
        ],
        "the agent that started is taken out and the room hears of the stop: {:?}",
        resume.log
    );
    assert_eq!(
        resume.events[..2],
        ["call_recording_resumed", "call_recording_stopped"]
    );
    assert!(resume.second.is_ok(), "the owner resumes again");
    assert_eq!(
        resume.log[5..],
        ["announce:false", "egress", "agent"],
        "the second resume starts its recorder and one agent"
    );
    assert_eq!(resume.events[2..], ["call_recording_resumed"]);
}

#[tokio::test]
async fn a_resume_whose_agent_fails_stops_its_recorder_and_puts_the_call_back_to_stopped() {
    let resume = resume_failing_once("agent", Some(RESUME_EGRESS)).await;

    assert!(matches!(resume.first, Err(CallError::Internal(_))));
    let first: Vec<_> = resume.log[..6].to_vec();
    assert!(
        first.contains(&format!("stop-egress:{RESUME_EGRESS}")),
        "the part's recorder is stopped: {first:?}"
    );
    assert!(first.contains(&"stop-agent".to_string()), "{first:?}");
    assert_eq!(first[5], "announce-stopped", "{first:?}");
    assert_eq!(
        resume.events[..2],
        ["call_recording_resumed", "call_recording_stopped"]
    );
    assert!(resume.second.is_ok(), "the owner resumes again");
    assert_eq!(resume.log[6..], ["announce:false", "egress", "agent"]);
}

#[tokio::test]
async fn a_resume_the_room_never_heard_of_starts_nothing_and_puts_the_call_back_to_stopped() {
    let resume = resume_failing_once("announce", None).await;

    assert!(matches!(resume.first, Err(CallError::Internal(_))));
    assert_eq!(
        resume.log[..3],
        ["announce:false", "stop-agent", "announce-stopped"],
        "nothing starts, and the room hears of the stop: {:?}",
        resume.log
    );
    assert_eq!(
        resume.events[..1],
        ["call_recording_stopped"],
        "participants never hear of a resume the room didn't"
    );
    assert!(resume.second.is_ok(), "the owner resumes again");
    assert_eq!(resume.log[3..], ["announce:false", "egress", "agent"]);
    assert_eq!(resume.events[1..], ["call_recording_resumed"]);
}

#[tokio::test]
async fn only_the_owner_may_resume_the_recording() {
    let mut repo = stop_repo(stopped_once(CallRecordingSettings::default()));
    repo.expect_resume_recording().never();
    let connection = RecordingConnectionService::default();
    let service = resume_service(repo, MockCallRtcClient::new(), connection.clone());

    let result = service
        .resume_call_recording(user("participant@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Forbidden(_))));
    assert!(connection.messages().is_empty());
}

#[tokio::test]
async fn a_recording_never_stopped_or_never_on_has_nothing_to_resume() {
    for recording in [
        CallRecordingSettings::default().into(),
        RECORDING_OFF.into(),
    ] {
        let mut repo = stop_repo(recording);
        repo.expect_resume_recording().never();
        let service = resume_service(
            repo,
            MockCallRtcClient::new(),
            RecordingConnectionService::default(),
        );

        let result = service
            .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
            .await;

        assert!(matches!(result, Err(CallError::Conflict(_))));
    }
}

#[tokio::test]
async fn a_resume_while_a_stop_is_under_way_is_refused() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .returning(|_| Box::pin(async { Ok(Some(started_event_call(STARTED_EVENT_CREATOR))) }));
    repo.expect_get_call_recording().returning(|_| {
        Box::pin(async { Ok(Some(stopped_once(CallRecordingSettings::default()))) })
    });
    repo.expect_claim_recording_change()
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_release_recording_change().never();
    repo.expect_resume_recording().never();
    let service = resume_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
    );

    let result = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Conflict(_))));
}

#[tokio::test]
async fn a_failed_resume_lets_go_of_the_recording_for_the_next_change() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .returning(|_| Box::pin(async { Ok(Some(started_event_call(STARTED_EVENT_CREATOR))) }));
    repo.expect_get_call_recording().returning(|_| {
        Box::pin(async { Ok(Some(stopped_once(CallRecordingSettings::default()))) })
    });
    repo.expect_claim_recording_change()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(change_until())) }));
    repo.expect_resume_recording()
        .times(1)
        .returning(|_| Box::pin(async { Err(anyhow::anyhow!("database unavailable")) }));
    repo.expect_release_recording_change()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(()) }));
    let service = resume_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
    );

    let result = service
        .resume_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Internal(_))));
}

/// What joining answers about a recording in `state`: (recording,
/// consent required, stopped, may stop, may resume, discarded).
async fn join_with_recording(
    joiner: &'static str,
    state: CallRecordingState,
) -> (bool, bool, bool, bool, bool, bool) {
    let repo = mock_get_or_create_repo_with_recording(
        GetOrCreateScenario::ExistingCall,
        started_event_call(STARTED_EVENT_CREATOR),
        Arc::default(),
        state.settings,
        state,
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
    (
        joined.recording_enabled,
        joined.consent_required,
        joined.recording_stopped,
        joined.can_stop_recording,
        joined.can_resume_recording,
        joined.recording_discarded,
    )
}

#[tokio::test]
async fn joining_a_stopped_recording_says_so_and_only_the_owner_may_resume_it() {
    assert_eq!(
        join_with_recording(
            "creator@example.com",
            stopped_once(RECORDING_ASKING_CONSENT)
        )
        .await,
        (false, false, true, false, true, false)
    );
    assert_eq!(
        join_with_recording(
            "requester@example.com",
            stopped_once(RECORDING_ASKING_CONSENT)
        )
        .await,
        (false, false, true, false, false, false)
    );
}

#[tokio::test]
async fn after_a_resume_participants_are_asked_to_agree_again_and_the_owner_may_stop_it() {
    assert_eq!(
        join_with_recording("requester@example.com", resumed(RECORDING_ASKING_CONSENT)).await,
        (true, true, false, false, false, false)
    );
    assert_eq!(
        join_with_recording("creator@example.com", resumed(RECORDING_ASKING_CONSENT)).await,
        (true, false, false, true, false, false)
    );
}

#[test]
fn only_what_was_said_inside_a_recorded_part_is_transcribed() {
    let state = resumed(CallRecordingSettings::default());
    let second = chrono::Duration::seconds(1);
    // Inside part 0, and inside part 1.
    assert!(state.transcribes(stopped_at() - second * 5, stopped_at()));
    assert!(state.transcribes(resumed_at(), resumed_at() + second * 5));
    // In the gap.
    assert!(!state.transcribes(stopped_at() + second, stopped_at() + second * 5));
    // Begun before the stop, ended after it.
    assert!(!state.transcribes(stopped_at() - second, stopped_at() + second));
    // Begun in the gap, ended after the resume.
    assert!(!state.transcribes(resumed_at() - second, resumed_at() + second));
    // Stopped again: nothing after the second stop.
    let mut stopped_twice = state.clone();
    let second_stop = resumed_at() + chrono::Duration::minutes(1);
    stopped_twice.stopped_at = Some(second_stop);
    stopped_twice.periods[1].stopped_at = Some(second_stop);
    assert!(stopped_twice.transcribes(second_stop - second, second_stop));
    assert!(!stopped_twice.transcribes(second_stop, second_stop + second));
    assert!(stopped_twice.is_stopped());
    assert!(!stopped_twice.asks_consent());
}

async fn ingest_into(state: CallRecordingState, said_from: DateTime<Utc>) -> usize {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .returning(|_| Box::pin(async { Ok(Some(started_event_call(STARTED_EVENT_CREATOR))) }));
    repo.expect_get_call_recording().returning(move |_| {
        let state = state.clone();
        Box::pin(async move { Ok(Some(state)) })
    });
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
    let mut segment = transcript_segment(Some(said_from + chrono::Duration::seconds(2)));
    segment.started_at = said_from;
    service
        .ingest_transcript_segment(&STARTED_EVENT_CHANNEL_ID, segment)
        .await
        .expect("ingest succeeds");
    stored.load(Ordering::SeqCst)
}

#[tokio::test]
async fn transcript_said_while_the_recording_was_stopped_is_dropped_on_ingest() {
    let state = resumed(CallRecordingSettings::default());
    assert_eq!(
        ingest_into(state.clone(), stopped_at() + chrono::Duration::seconds(10)).await,
        0
    );
    assert_eq!(
        ingest_into(state, resumed_at() + chrono::Duration::seconds(1)).await,
        1
    );
}

#[tokio::test]
async fn a_later_part_finishing_after_the_call_ended_says_the_recording_is_ready() {
    let broker = RecordingEventBroker::default();
    let mut repo = MockCallRepository::new();
    let archived_call = STARTED_EVENT_CALL_ID;
    repo.expect_set_recording_part_key()
        .times(1)
        .returning(move |egress_id, key| {
            assert_eq!(egress_id, RESUME_EGRESS);
            assert_eq!(key, "room/part-1.mp4");
            Box::pin(async move {
                Ok(Some(RecordingPartFile {
                    call_id: archived_call,
                    discarded: None,
                    archived: true,
                    channel_id: Some(STARTED_EVENT_CHANNEL_ID),
                }))
            })
        });
    // Part 1's recorder is not the call's own (part 0's).
    repo.expect_get_call_record_by_egress_id()
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_set_active_call_recording_key()
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let service: BaseWebhookCallService<StubConnectionService> = CallServiceImpl::new(
        repo,
        egress_ended_rtc_client(
            Some(RESUME_EGRESS),
            Some("s3://recordings/calls/room/part-1.mp4"),
        ),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    let service = service.with_event_broker(broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("webhook handled");

    let events = broker.events();
    let [event] = events.as_slice() else {
        panic!("expected one event, got {events:?}")
    };
    assert_eq!(event.envelope["event_type"], "call.recording_ready");
    assert_eq!(
        event.envelope["metadata"]["call_id"],
        json!(STARTED_EVENT_CALL_ID)
    );
}

fn parts_record() -> CallRecord {
    let mut record = call_record_for_mutation();
    record.channel_id = None;
    record.recording_key = Some("recording.mp4".to_string());
    record.recording_parts = vec![
        CallRecordingPart {
            index: 0,
            started_at: started_event_timestamp(),
            stopped_at: Some(stopped_at()),
            recording_started_at: None,
            recording_key: Some("recording.mp4".to_string()),
            recording_url: None,
        },
        CallRecordingPart {
            index: 1,
            started_at: resumed_at(),
            stopped_at: None,
            recording_started_at: None,
            recording_key: Some("part-1.mp4".to_string()),
            recording_url: None,
        },
    ];
    record
}

/// Storage that answers each key with its own name as the bytes.
struct NamedRecordingStorage;

impl RecordingStorage for NamedRecordingStorage {
    async fn open_recording(
        &self,
        recording_key: &str,
    ) -> anyhow::Result<Option<RecordingDownload>> {
        let bytes = recording_key.as_bytes().to_vec();
        Ok(Some(RecordingDownload {
            content_type: "video/mp4".to_string(),
            content_length: bytes.len() as u64,
            chunks: Box::pin(futures::stream::iter([Ok(bytes)])),
        }))
    }

    async fn presign_recording_url(&self, key: &str) -> anyhow::Result<String> {
        Ok(format!("https://recordings.example.com/{key}"))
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

fn parts_service() -> impl CallService {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .returning(|_| Box::pin(async { Ok(Some(parts_record())) }));
    repo.expect_has_declined()
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo,
        MockRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        NamedRecordingStorage,
        "wss://example.com",
    );
    service
}

async fn downloaded(part: Option<i16>) -> Result<Vec<u8>, CallError> {
    let recording = parts_service()
        .get_call_recording(reader_receipt(), part)
        .await?;
    Ok(recording
        .chunks
        .collect::<Vec<_>>()
        .await
        .into_iter()
        .collect::<anyhow::Result<Vec<_>>>()
        .unwrap()
        .concat())
}

#[tokio::test]
async fn each_part_of_a_resumed_recording_downloads_on_its_own() {
    assert_eq!(downloaded(None).await.unwrap(), b"recording.mp4");
    assert_eq!(downloaded(Some(0)).await.unwrap(), b"recording.mp4");
    assert_eq!(downloaded(Some(1)).await.unwrap(), b"part-1.mp4");
    assert!(matches!(
        downloaded(Some(2)).await,
        Err(CallError::NotFound(_))
    ));
}

#[tokio::test]
async fn the_record_of_a_resumed_recording_links_each_part() {
    let record = parts_service()
        .get_call_record(reader_receipt())
        .await
        .expect("record");
    let urls: Vec<_> = record
        .recording_parts
        .iter()
        .map(|part| part.recording_url.clone())
        .collect();
    assert_eq!(
        urls,
        vec![
            Some("https://recordings.example.com/recording.mp4".to_string()),
            Some("https://recordings.example.com/part-1.mp4".to_string()),
        ]
    );
}

/// A summarizer that keeps what it was asked to summarize.
#[derive(Clone, Default)]
struct KeepingSummarizer {
    said: Arc<Mutex<Vec<String>>>,
}

impl CallSummarizer for KeepingSummarizer {
    type Err = anyhow::Error;

    async fn summarize_call(
        &self,
        _: &Uuid,
        transcript: Vec<CallRecordTranscriptSegment>,
    ) -> Result<Option<String>, Self::Err> {
        *self.said.lock().unwrap() = transcript.into_iter().map(|s| s.content).collect();
        Ok(Some(SUMMARIZED_EVENT_SUMMARY.to_string()))
    }

    async fn generate_call_name(&self, _: &Uuid, _: &str) -> Result<Option<String>, Self::Err> {
        Ok(None)
    }

    async fn generate_custom_speakers(
        &self,
        _: Vec<crate::domain::models::EnrichedCallTranscript>,
        _: Vec<MacroUserIdStr<'static>>,
    ) -> Result<Vec<crate::domain::models::CallTranscriptCustomSpeakerResult>, Self::Err> {
        Ok(Vec::new())
    }
}

#[tokio::test]
async fn the_summary_of_a_resumed_recording_covers_every_part() {
    let mut record = stopped_summarized_record();
    record.recording_stopped_at = None;
    record.recording_parts = parts_record().recording_parts;
    let mut later = record.transcript[0].clone();
    later.content = "said after the resume".to_string();
    later.sequence_num += 1;
    record.transcript.push(later);
    let mut repo = MockCallRepository::new();
    repo.expect_get_enhanced_call_record_transcripts()
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(record)) }));
    repo.expect_insert_call_summary()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(true) }));
    repo.expect_set_custom_name_if_null()
        .returning(|_, _| Box::pin(async { Ok(true) }));
    let summarizer = KeepingSummarizer::default();
    let said = summarizer.said.clone();
    let service = CallServiceImpl::new(
        repo,
        MockRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    )
    .with_summarizer(summarizer);

    service
        .summarize_call(&SUMMARIZED_EVENT_CALL_ID)
        .await
        .expect("summarization succeeds");

    let said = said.lock().unwrap().clone();
    assert_eq!(said.len(), 2, "{said:?}");
    assert_eq!(said[1], "said after the resume");
}

// ---------------------------------------------------------------------------
// Discarding a live call's recording
// ---------------------------------------------------------------------------

const DISCARDED_FILE: &str = "room/part-0.mp4";
const DISCARDED_PREVIEW: &str = "calls/room/part-0/PREVIEW.jpg";

fn discarded_at() -> DateTime<Utc> {
    stopped_at() + chrono::Duration::seconds(1)
}

fn discarded_part() -> DiscardedPartFiles {
    DiscardedPartFiles {
        call_id: STARTED_EVENT_CALL_ID,
        part_index: 0,
        recording_key: Some(DISCARDED_FILE.to_string()),
        preview_key: Some(DISCARDED_PREVIEW.to_string()),
    }
}

fn discarded(newly_discarded: bool) -> DiscardedCallRecording {
    DiscardedCallRecording {
        stopped: StoppedCallRecording {
            stopped_at: stopped_at(),
            egress_id: Some(STOP_EGRESS.to_string()),
        },
        discarded_at: discarded_at(),
        newly_discarded,
        parts: 1,
        transcript_segments: if newly_discarded { 3 } else { 0 },
        files: vec![discarded_part()],
    }
}

/// Expect the discarded part's files to be recorded as deleted `times`.
fn expect_files_marked_deleted(repo: &mut MockCallRepository, times: usize) {
    repo.expect_mark_discarded_files_deleted()
        .times(times)
        .returning(|files| {
            assert_eq!(*files, discarded_part());
            Box::pin(async { Ok(true) })
        });
}

/// Recording storage that keeps what was deleted, failing every delete when
/// `failing`.
#[derive(Clone, Default)]
struct DeletingRecordingStorage {
    deleted: Arc<Mutex<Vec<String>>>,
    failing: bool,
}

impl DeletingRecordingStorage {
    fn deleted(&self) -> Vec<String> {
        let mut deleted = self.deleted.lock().unwrap().clone();
        deleted.sort();
        deleted
    }

    fn delete(&self, key: &str) -> anyhow::Result<()> {
        if self.failing {
            anyhow::bail!("storage unavailable");
        }
        self.deleted.lock().unwrap().push(key.to_string());
        Ok(())
    }
}

impl RecordingStorage for DeletingRecordingStorage {
    async fn open_recording(&self, _: &str) -> anyhow::Result<Option<RecordingDownload>> {
        unreachable!()
    }

    async fn presign_recording_url(&self, _: &str) -> anyhow::Result<String> {
        unreachable!()
    }

    async fn presign_recording_preview_url(&self, _: &str) -> anyhow::Result<String> {
        unreachable!()
    }

    async fn delete_recording(&self, recording_key: &str) -> anyhow::Result<()> {
        self.delete(recording_key)
    }

    async fn delete_recording_preview(&self, preview_key: &str) -> anyhow::Result<()> {
        self.delete(preview_key)
    }
}

fn expect_discarded(repo: &mut MockCallRepository, answer: DiscardedCallRecording) {
    repo.expect_discard_recording()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, STARTED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(answer)) })
        });
}

/// An RTC client that expects the started call's recorder and transcription
/// agent to be stopped once and, when they stop, the room told the recording
/// stopped and then that it was discarded.
fn discarding_rtc(egress: anyhow::Result<()>) -> MockCallRtcClient {
    let stops = usize::from(egress.is_ok());
    let room = STARTED_EVENT_CHANNEL_ID.to_string();
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_stop_egress().times(1).return_once(|egress_id| {
        assert_eq!(egress_id, STOP_EGRESS);
        Box::pin(async move { egress })
    });
    rtc.expect_stop_transcription()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    let mut sequence = mockall::Sequence::new();
    rtc.expect_announce_recording_stopped()
        .times(stops)
        .in_sequence(&mut sequence)
        .returning(|_| Box::pin(async { Ok(()) }));
    rtc.expect_announce_recording_discarded()
        .times(stops)
        .in_sequence(&mut sequence)
        .returning(move |room_name| {
            assert_eq!(room_name, room);
            Box::pin(async { Ok(()) })
        });
    rtc.expect_dispatch_transcription_agent().never();
    rtc
}

fn discard_service(
    repo: MockCallRepository,
    rtc: MockCallRtcClient,
    connection: RecordingConnectionService,
    storage: DeletingRecordingStorage,
) -> impl CallService {
    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo,
        rtc,
        connection,
        NoOpEntityAccessService,
        StubNotificationIngress,
        storage,
        "wss://livekit.example.com",
    );
    service
}

#[tokio::test]
async fn the_owner_discards_the_recording_its_files_are_deleted_and_everyone_is_told() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    expect_marked_stopped(&mut repo);
    expect_discarded(&mut repo, discarded(true));
    expect_files_marked_deleted(&mut repo, 1);
    let connection = RecordingConnectionService::default();
    let storage = DeletingRecordingStorage::default();
    let service = discard_service(
        repo,
        discarding_rtc(Ok(())),
        connection.clone(),
        storage.clone(),
    );

    let answer = service
        .discard_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("the owner discards the recording");

    assert_eq!(answer.call_id, STARTED_EVENT_CALL_ID);
    assert_eq!(answer.discarded_at, discarded_at());
    // The file, its stored preview, and the previews derived from its key.
    let mut expected = vec![DISCARDED_FILE.to_string(), DISCARDED_PREVIEW.to_string()];
    expected.extend(super::super::derive_preview_keys_from_recording_key(
        DISCARDED_FILE,
    ));
    expected.sort();
    expected.dedup();
    assert_eq!(storage.deleted(), expected);
    let messages = connection.messages();
    let [stopped, message] = messages.as_slice() else {
        panic!("expected the stop's participant event, then the discard's")
    };
    assert_eq!(stopped.message_type, "call_recording_stopped");
    assert_eq!(message.message_type, "call_recording_discarded");
    assert_eq!(message.users, vec![STOP_PARTICIPANT.to_string()]);
    assert_eq!(
        message.message,
        json!({
            "call_id": STARTED_EVENT_CALL_ID,
            "channel_id": STARTED_EVENT_CHANNEL_ID,
            "discarded_at": discarded_at(),
        })
    );
}

#[tokio::test]
async fn discarding_again_answers_with_the_first_discard_and_redoes_the_steps() {
    let mut repo = stop_repo(stopped(CallRecordingSettings::default()));
    expect_marked_stopped(&mut repo);
    expect_discarded(&mut repo, discarded(false));
    expect_files_marked_deleted(&mut repo, 1);
    let storage = DeletingRecordingStorage::default();
    let service = discard_service(
        repo,
        discarding_rtc(Ok(())),
        RecordingConnectionService::default(),
        storage.clone(),
    );

    let answer = service
        .discard_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await
        .expect("a second discard succeeds");

    assert_eq!(answer.discarded_at, discarded_at());
    assert!(storage.deleted().contains(&DISCARDED_FILE.to_string()));
}

#[tokio::test]
async fn only_the_owner_may_discard_the_recording() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    repo.expect_discard_recording().never();
    let connection = RecordingConnectionService::default();
    let storage = DeletingRecordingStorage::default();
    let service = discard_service(
        repo,
        MockCallRtcClient::new(),
        connection.clone(),
        storage.clone(),
    );

    let result = service
        .discard_call_recording(user("participant@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Forbidden(_))));
    assert!(connection.messages().is_empty());
    assert!(storage.deleted().is_empty());
}

#[tokio::test]
async fn a_discard_while_another_change_holds_the_recording_is_refused() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .returning(|_| Box::pin(async { Ok(Some(started_event_call(STARTED_EVENT_CREATOR))) }));
    repo.expect_get_call_recording()
        .returning(|_| Box::pin(async { Ok(Some(CallRecordingSettings::default().into())) }));
    repo.expect_claim_recording_change()
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_release_recording_change().never();
    repo.expect_discard_recording().never();
    let service = discard_service(
        repo,
        MockCallRtcClient::new(),
        RecordingConnectionService::default(),
        DeletingRecordingStorage::default(),
    );

    let result = service
        .discard_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    assert!(matches!(result, Err(CallError::Conflict(_))));
}

#[tokio::test]
async fn a_discard_whose_recorder_would_not_stop_deletes_nothing_yet_and_is_not_announced() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    expect_marked_stopped(&mut repo);
    repo.expect_discard_recording().never();
    let connection = RecordingConnectionService::default();
    let storage = DeletingRecordingStorage::default();
    let service = discard_service(
        repo,
        discarding_rtc(Err(anyhow::anyhow!("egress unavailable"))),
        connection.clone(),
        storage.clone(),
    );

    let result = service
        .discard_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    // As a stop that failed: the owner retries, which redoes every step.
    assert!(matches!(result, Err(CallError::Internal(_))));
    assert!(connection.messages().is_empty());
    assert!(storage.deleted().is_empty());
}

#[tokio::test]
async fn a_discard_whose_files_could_not_be_deleted_leaves_them_pending_for_the_sweeper() {
    let mut repo = stop_repo(CallRecordingSettings::default().into());
    expect_marked_stopped(&mut repo);
    expect_discarded(&mut repo, discarded(true));
    expect_files_marked_deleted(&mut repo, 0);
    let connection = RecordingConnectionService::default();
    let service = discard_service(
        repo,
        discarding_rtc(Ok(())),
        connection.clone(),
        DeletingRecordingStorage {
            failing: true,
            ..Default::default()
        },
    );

    let result = service
        .discard_call_recording(user("creator@example.com"), STARTED_EVENT_CALL_ID)
        .await;

    // The record keeps nothing already, and the sweeper deletes the files.
    assert!(result.is_ok());
    let told: Vec<_> = connection
        .messages()
        .into_iter()
        .map(|message| message.message_type)
        .collect();
    assert_eq!(
        told,
        vec!["call_recording_stopped", "call_recording_discarded"]
    );
}

#[tokio::test]
async fn a_recorder_that_finishes_after_the_discard_has_its_file_deleted_not_attached() {
    let broker = RecordingEventBroker::default();
    let mut repo = MockCallRepository::new();
    repo.expect_set_recording_part_key()
        .times(1)
        .returning(|egress_id, key| {
            assert_eq!(egress_id, STOP_EGRESS);
            assert_eq!(key, DISCARDED_FILE);
            Box::pin(async {
                Ok(Some(RecordingPartFile {
                    call_id: STARTED_EVENT_CALL_ID,
                    discarded: Some(discarded_part()),
                    archived: true,
                    channel_id: Some(STARTED_EVENT_CHANNEL_ID),
                }))
            })
        });
    repo.expect_get_call_record_by_egress_id().never();
    repo.expect_set_recording_key().never();
    repo.expect_set_active_call_recording_key().never();
    expect_files_marked_deleted(&mut repo, 1);
    let storage = DeletingRecordingStorage::default();
    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo,
        egress_ended_rtc_client(
            Some(STOP_EGRESS),
            Some("s3://recordings/calls/room/part-0.mp4"),
        ),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        storage.clone(),
        "wss://livekit.example.com",
    );
    let service = service.with_event_broker(broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("webhook handled");

    assert!(storage.deleted().contains(&DISCARDED_FILE.to_string()));
    assert!(
        broker.events().is_empty(),
        "a discarded file is never announced"
    );
}

#[tokio::test]
async fn joining_a_discarded_recording_says_it_is_not_recorded_rather_than_paused() {
    let mut state = stopped_once(RECORDING_ASKING_CONSENT);
    state.discarded_at = Some(discarded_at());
    assert_eq!(
        join_with_recording("creator@example.com", state.clone()).await,
        (false, false, true, false, true, true)
    );
    assert_eq!(
        join_with_recording("requester@example.com", state.clone()).await,
        (false, false, true, false, false, true)
    );
    // Resumed and stopped again: paused, and only what came after is kept.
    let mut stopped_again = state;
    stopped_again.stopped_at = Some(discarded_at() + chrono::Duration::minutes(1));
    assert_eq!(
        join_with_recording("creator@example.com", stopped_again).await,
        (false, false, true, false, true, false)
    );
}

#[test]
fn nothing_said_before_a_discard_is_transcribed() {
    let mut state = resumed(CallRecordingSettings::default());
    state.discarded_at = Some(resumed_at() - chrono::Duration::seconds(30));
    let second = chrono::Duration::seconds(1);
    // Inside part 0, which the discard took.
    assert!(!state.transcribes(stopped_at() - second * 5, stopped_at()));
    // Inside part 1, recorded after it.
    assert!(state.transcribes(resumed_at(), resumed_at() + second * 5));
}

#[tokio::test]
async fn the_sweeper_deletes_discarded_files_a_failed_delete_left_behind() {
    for failing in [false, true] {
        let mut repo = MockCallRepository::new();
        repo.expect_list_discarded_files()
            .times(1)
            .returning(|_| Box::pin(async { Ok(vec![discarded_part()]) }));
        // Recorded as deleted only once every file is gone; otherwise the
        // part stays pending for the next sweep.
        expect_files_marked_deleted(&mut repo, usize::from(!failing));
        let storage = DeletingRecordingStorage {
            failing,
            ..Default::default()
        };
        let service = discard_service(
            repo,
            MockCallRtcClient::new(),
            RecordingConnectionService::default(),
            storage.clone(),
        );

        service
            .sweep_discarded_recording_files()
            .await
            .expect("the sweep runs");

        assert_eq!(
            storage.deleted().contains(&DISCARDED_FILE.to_string()),
            !failing
        );
    }
}
