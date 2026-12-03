use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use connection::domain::models::{ConnectionError, InvalidationEvent};
use connection::domain::ports::ConnectionService;
use entity_access::domain::models::{
    EditAccessLevel, EntityAccessReceipt, EntityType, ViewAccessLevel,
};
use entity_access::domain::ports::NoOpEntityAccessService;
use entity_mutation::{DeleteEntityPermanently, UpdateEntitySharePolicy};
use macro_event_broker::{EventBrokerError, MacroEvent, MacroEventBroker};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use models_permissions::share_permission::UpdateSharePermissionRequestV2;
use models_permissions::share_permission::access_level::AccessLevel;
use models_permissions::share_permission::team_share::{
    TeamShareFacts, TeamShareGrant, TeamShareLevel,
};
use notification::domain::models::apple::VoipPushPayload;
use notification::domain::service::NotificationIngress;
use serde_json::json;
use upstream_error::{UpstreamError, UpstreamFailure};
use uuid::Uuid;

mod access;
mod active_meetings;
mod channel_startup;
mod guest_chat;
mod join;
mod meeting_invites;
mod meeting_participants;
mod meeting_startup;
mod orphan_rooms;
mod recording;

use crate::domain::meetings::GuestId;
use crate::domain::models::{
    ActiveCallSummary, AddParticipantError, ArchivedCall, Call, CallError, CallParticipant,
    CallRecord, CallRecordTranscriptSegment, CallWebhookEvent, DeletedCallRecordStorageKeys,
    EditCallRecordRequest, EgressS3Config, RingStatus, RtcRoom, StoppedCallRecording,
    TranscriptSegmentRequest, VerifiedRingToken, VoipPushPayloadRequest,
};
use crate::domain::ports::{
    CallRtcClient, CallService, CallSummarizer, MockCallRepository, MockCallRtcClient,
    NoOpVoiceRepository,
};

use super::{
    CallServiceImpl, NoopCallSummarizer, derive_preview_key_from_recording_key,
    derive_preview_keys_from_recording_key, exclude_voip_recipients, extract_recording_key,
    group_recipients_by_channel_name, resolve_ring_status,
};

#[cfg(feature = "outbound")]
use macro_db_migrator::MACRO_DB_MIGRATIONS;

fn user(email: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

struct MockRtcClient {
    tokens: Mutex<HashMap<String, anyhow::Result<String>>>,
    generate_calls: Mutex<Vec<(String, String)>>,
    /// `(room_name, identity)` for each participant removal.
    removed: Arc<Mutex<Vec<(String, String)>>>,
    /// Identities connected per room; a room missing here does not exist.
    rooms: Mutex<HashMap<String, Vec<String>>>,
    /// Each egress id the service stopped.
    stopped_egress: Arc<Mutex<Vec<String>>>,
    /// Each room the transcription agent was taken out of.
    stopped_transcription: Arc<Mutex<Vec<String>>>,
    /// Fail every egress stop with this error.
    egress_stop_failure: Option<UpstreamError>,
    /// An egress whose stop never answers.
    hung_egress: Option<&'static str>,
}

impl MockRtcClient {
    fn new() -> Self {
        Self {
            tokens: Mutex::new(HashMap::new()),
            generate_calls: Mutex::new(Vec::new()),
            removed: Arc::default(),
            rooms: Mutex::default(),
            stopped_egress: Arc::default(),
            stopped_transcription: Arc::default(),
            egress_stop_failure: None,
            hung_egress: None,
        }
    }

    fn with_room(self, room_name: &str, identities: &[&str]) -> Self {
        self.rooms.lock().unwrap().insert(
            room_name.to_string(),
            identities
                .iter()
                .map(|identity| identity.to_string())
                .collect(),
        );
        self
    }

    fn set_token(&self, identity: &str, token: anyhow::Result<String>) {
        self.tokens
            .lock()
            .unwrap()
            .insert(identity.to_string(), token);
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.generate_calls.lock().unwrap().clone()
    }
}

impl CallRtcClient for MockRtcClient {
    async fn prepare_room(&self, room_name: &str) -> anyhow::Result<()> {
        self.create_room(room_name).await
    }
    async fn generate_guest_token(
        &self,
        room: &str,
        guest_id: GuestId,
        _name: &str,
    ) -> anyhow::Result<String> {
        Ok(format!("guest-token:{room}:{guest_id}"))
    }
    async fn remove_guest(&self, _room: &str, _guest_id: GuestId) -> anyhow::Result<()> {
        Ok(())
    }

    async fn remove_bot(&self, _room: &str, _bot_id: bot_id::BotId) -> anyhow::Result<()> {
        Ok(())
    }

    async fn create_room(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn delete_room(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn list_rooms(&self) -> anyhow::Result<Vec<RtcRoom>> {
        Ok(Vec::new())
    }

    async fn generate_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<String> {
        let key = participant_identity.as_ref().to_string();
        self.generate_calls
            .lock()
            .unwrap()
            .push((room_name.to_string(), key.clone()));
        let mut tokens = self.tokens.lock().unwrap();
        tokens
            .remove(&key)
            .unwrap_or_else(|| Ok(format!("default-token-{key}")))
    }

    async fn generate_named_token(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'_>,
        _name: &str,
    ) -> anyhow::Result<String> {
        self.generate_token(room_name, participant_identity).await
    }

    async fn generate_program_token(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'_>,
        _program: &str,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        self.generate_token(room_name, participant_identity).await
    }

    async fn generate_bot_token(
        &self,
        _room_name: &str,
        bot_id: bot_id::BotId,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        Ok(format!("bot-token:{bot_id:?}"))
    }

    async fn build_voip_push_payloads<'a>(
        &self,
        request: VoipPushPayloadRequest<'a>,
    ) -> Vec<(MacroUserIdStr<'static>, VoipPushPayload)> {
        let mut payloads = Vec::new();
        for recipient_id in request.recipients {
            let livekit_token = match self
                .generate_token(request.room_name, recipient_id.clone())
                .await
            {
                Ok(livekit_token) => livekit_token,
                Err(_) => continue,
            };
            payloads.push((
                recipient_id.clone(),
                VoipPushPayload {
                    aps: Default::default(),
                    call_id: request.call_id.to_string(),
                    channel_id: request.channel_id.to_string(),
                    channel_name: request.channel_name.to_string(),
                    caller_name: request.caller_name.to_string(),
                    livekit_server_url: Some(request.livekit_server_url.to_string()),
                    livekit_token: Some(livekit_token),
                    ring_status_url: request.ring_status_url.map(str::to_string),
                },
            ));
        }

        payloads
    }

    async fn remove_participant<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<()> {
        self.removed.lock().unwrap().push((
            room_name.to_string(),
            participant_identity.as_ref().to_string(),
        ));
        Ok(())
    }

    async fn list_meeting_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<crate::domain::meetings::MeetingRtcParticipant>>> {
        Ok(None)
    }

    async fn list_live_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<crate::domain::models::LiveCallParticipant>>> {
        Ok(None)
    }

    async fn list_participant_identities(
        &self,
        room_name: &str,
    ) -> anyhow::Result<Option<Vec<String>>> {
        Ok(self.rooms.lock().unwrap().get(room_name).cloned())
    }

    async fn start_room_composite_egress(
        &self,
        _room_name: &str,
        _s3_config: &EgressS3Config,
    ) -> anyhow::Result<String> {
        Ok("egress-id".to_string())
    }

    async fn stop_egress(&self, egress_id: &str) -> Result<(), CallError> {
        if let Some(failure) = self.egress_stop_failure {
            return Err(CallError::Upstream(failure));
        }
        if self.hung_egress == Some(egress_id) {
            std::future::pending::<()>().await;
        }
        self.stopped_egress
            .lock()
            .unwrap()
            .push(egress_id.to_string());
        Ok(())
    }

    fn receive_webhook(
        &self,
        _body: &str,
        _auth_token: &str,
    ) -> Result<CallWebhookEvent, CallError> {
        unreachable!("receive_webhook not exercised by these tests")
    }

    fn verify_access_token(&self, _token: &str) -> anyhow::Result<VerifiedRingToken> {
        unreachable!("verify_access_token not exercised by these tests")
    }

    async fn dispatch_transcription_agent(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn stop_transcription_agent(&self, room_name: &str) -> Result<(), CallError> {
        self.stopped_transcription
            .lock()
            .unwrap()
            .push(room_name.to_string());
        Ok(())
    }
}

fn configured_repository_clones() -> &'static Mutex<HashMap<usize, MockCallRepository>> {
    static REPOSITORIES: OnceLock<Mutex<HashMap<usize, MockCallRepository>>> = OnceLock::new();
    REPOSITORIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn configure_repository_clone(repo: &MockCallRepository, cloned_repo: MockCallRepository) {
    let repo_address = repo as *const MockCallRepository as usize;
    let previous = configured_repository_clones()
        .lock()
        .unwrap()
        .insert(repo_address, cloned_repo);
    assert!(previous.is_none(), "repository clone already configured");
}

// Spawned post-archive workflows clone the repository. Tests that exercise a
// spawned repository operation install a purpose-built clone; other tests get
// the empty stable-voice result needed by the default voice-processing path.
impl Clone for MockCallRepository {
    fn clone(&self) -> Self {
        let repo_address = self as *const Self as usize;
        if let Some(repo) = configured_repository_clones()
            .lock()
            .unwrap()
            .remove(&repo_address)
        {
            return repo;
        }

        let mut repo = Self::new();
        repo.expect_get_stable_speaker_voices_for_call_record()
            .returning(|_| Box::pin(async { Ok(Vec::new()) }));
        repo
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PublishedCallEvent {
    topic: &'static str,
    key: String,
    envelope: serde_json::Value,
}

#[derive(Clone, Default)]
struct RecordingEventBroker {
    events: Arc<Mutex<Vec<PublishedCallEvent>>>,
    attempts: Arc<AtomicUsize>,
    fail_scheduling: bool,
}

impl RecordingEventBroker {
    fn failing() -> Self {
        Self {
            fail_scheduling: true,
            ..Self::default()
        }
    }

    fn events(&self) -> Vec<PublishedCallEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.topic == "macro.calls")
            .cloned()
            .collect()
    }

    fn notifications(&self) -> Vec<PublishedCallEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.topic == "macro.call_notifications")
            .cloned()
            .collect()
    }

    fn attempts(&self) -> usize {
        self.attempts.load(Ordering::SeqCst)
    }
}

impl MacroEventBroker for RecordingEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        if self.fail_scheduling {
            return Err(EventBrokerError::Publish(
                "intentional scheduling failure".to_string(),
            ));
        }

        self.events.lock().unwrap().push(PublishedCallEvent {
            topic: event.topic(),
            key: event.key().to_string(),
            envelope: serde_json::to_value(event.event())?,
        });

        Ok(tokio::spawn(async { Ok(()) }))
    }
}

#[derive(Clone, Copy)]
struct StubConnectionService;

impl ConnectionService for StubConnectionService {
    async fn send_invalidation_event<'a, T: std::fmt::Debug + serde::Serialize + Send>(
        &self,
        _invalidation_event: InvalidationEvent<'a, T>,
    ) -> Result<(), ConnectionError> {
        Ok(())
    }

    async fn send_channel_message<'a>(
        &self,
        _users: &[MacroUserIdStr<'a>],
        _message_type: &str,
        _message: serde_json::Value,
    ) -> Result<(), ConnectionError> {
        Ok(())
    }
}

#[derive(Clone)]
struct SentChannelMessage {
    users: Vec<String>,
    message_type: String,
    message: serde_json::Value,
}

#[derive(Clone, Default)]
struct RecordingConnectionService {
    messages: Arc<Mutex<Vec<SentChannelMessage>>>,
}

impl RecordingConnectionService {
    fn messages(&self) -> Vec<SentChannelMessage> {
        self.messages.lock().unwrap().clone()
    }
}

impl ConnectionService for RecordingConnectionService {
    async fn send_invalidation_event<'a, T: std::fmt::Debug + serde::Serialize + Send>(
        &self,
        _invalidation_event: InvalidationEvent<'a, T>,
    ) -> Result<(), ConnectionError> {
        Ok(())
    }

    async fn send_channel_message<'a>(
        &self,
        users: &[MacroUserIdStr<'a>],
        message_type: &str,
        message: serde_json::Value,
    ) -> Result<(), ConnectionError> {
        self.messages.lock().unwrap().push(SentChannelMessage {
            users: users.iter().map(|u| u.as_ref().to_string()).collect(),
            message_type: message_type.to_string(),
            message,
        });
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct StubNotificationIngress;

impl NotificationIngress for StubNotificationIngress {
    async fn send_notification<
        'a,
        T: notification::domain::models::Notification + Clone + 'static,
        U: serde::Serialize + Send + Sync + 'static,
    >(
        &'a self,
        _request: notification::domain::models::request::SendNotificationRequest<'a, T, U>,
    ) -> Result<
        Option<notification::domain::models::NotificationResult<'a>>,
        rootcause::Report<notification::domain::service::SendNotificationError>,
    > {
        unreachable!("notification sending is not exercised by get_or_create_call tests")
    }
}

#[derive(Clone, Copy)]
struct StubRecordingStorage;

impl crate::domain::ports::RecordingStorage for StubRecordingStorage {
    async fn open_recording(
        &self,
        _recording_key: &str,
    ) -> anyhow::Result<Option<crate::domain::ports::RecordingDownload>> {
        unreachable!("recording download is not exercised by get_or_create_call tests")
    }

    async fn presign_recording_url(&self, _recording_key: &str) -> anyhow::Result<String> {
        unreachable!("recording reads are not exercised by get_or_create_call tests")
    }

    async fn presign_recording_preview_url(&self, _preview_key: &str) -> anyhow::Result<String> {
        unreachable!("recording reads are not exercised by get_or_create_call tests")
    }

    async fn delete_recording(&self, _recording_key: &str) -> anyhow::Result<()> {
        unreachable!("recording deletion is not exercised by get_or_create_call tests")
    }

    async fn delete_recording_preview(&self, _preview_key: &str) -> anyhow::Result<()> {
        unreachable!("recording deletion is not exercised by get_or_create_call tests")
    }
}

const STARTED_EVENT_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6c7);
const STARTED_EVENT_CHANNEL_ID: Uuid = Uuid::from_u128(0x3f6f8b0a_6f9f_4a3f_9c3a_2b1e5d4c7a90);
const STARTED_EVENT_CREATOR: &str = "macro|creator@example.com";

#[derive(Clone, Copy)]
enum GetOrCreateScenario {
    CreatorWins,
    RaceLoses,
    ExistingCall,
}

fn started_event_timestamp() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-07-27T18:01:02Z")
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

fn started_event_call(created_by: &str) -> Call {
    Call {
        id: STARTED_EVENT_CALL_ID,
        channel_id: Some(STARTED_EVENT_CHANNEL_ID),
        room_name: STARTED_EVENT_CHANNEL_ID.to_string(),
        created_by: created_by.to_string(),
        created_at: started_event_timestamp(),
        egress_id: None,
        recording_stopped_at: None,
    }
}

fn mock_get_or_create_repo(scenario: GetOrCreateScenario, call: Call) -> MockCallRepository {
    mock_get_or_create_repo_storing(scenario, call, Arc::default())
}

/// The same scenarios, recording whether the call was stored with a channel thread.
fn mock_get_or_create_repo_storing(
    scenario: GetOrCreateScenario,
    call: Call,
    channel_thread_stored: Arc<Mutex<Option<bool>>>,
) -> MockCallRepository {
    let mut repo = MockCallRepository::new();

    match scenario {
        GetOrCreateScenario::CreatorWins => {
            repo.expect_get_call_by_channel_id()
                .times(1)
                .returning(|_| Box::pin(async { Ok(None) }));

            repo.expect_create_call().times(1).return_once(
                move |call_id, channel_id, room_name, _, channel_thread| {
                    *channel_thread_stored.lock().unwrap() = Some(channel_thread);
                    assert_eq!(room_name, call_id.to_string());
                    assert_ne!(room_name, channel_id.to_string());
                    Box::pin(async move { Ok(Some(call)) })
                },
            );
        }
        GetOrCreateScenario::RaceLoses => {
            let mut sequence = mockall::Sequence::new();
            repo.expect_get_call_by_channel_id()
                .times(1)
                .in_sequence(&mut sequence)
                .returning(|_| Box::pin(async { Ok(None) }));
            repo.expect_get_call_by_channel_id()
                .times(1)
                .in_sequence(&mut sequence)
                .return_once(move |_| Box::pin(async move { Ok(Some(call)) }));
            repo.expect_create_call()
                .times(1)
                .returning(|_, _, _, _, _| Box::pin(async { Ok(None) }));
        }
        GetOrCreateScenario::ExistingCall => {
            repo.expect_get_call_by_channel_id()
                .times(1)
                .return_once(move |_| Box::pin(async move { Ok(Some(call)) }));
        }
    }

    repo.expect_find_active_call_for_user()
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_set_participant_client()
        .times(1)
        .withf(|_, _, client| client == "person")
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_add_participant()
        .times(1)
        .returning(|call_id, user_id| {
            let participant = CallParticipant {
                call_id: *call_id,
                user_id: user_id.as_ref().to_string(),
                joined_at: started_event_timestamp(),
            };
            Box::pin(async move { Ok(participant) })
        });

    repo
}

type BaseGetOrCreateCallService<Cn, B = macro_event_broker::NoopMacroEventBroker> = CallServiceImpl<
    MockCallRepository,
    MockRtcClient,
    Cn,
    NoOpEntityAccessService,
    StubNotificationIngress,
    StubRecordingStorage,
    NoopCallSummarizer,
    (),
    NoOpVoiceRepository,
    B,
>;

fn build_get_or_create_service<B: MacroEventBroker + Clone, Cn: ConnectionService>(
    mut repo: MockCallRepository,
    connection_service: Cn,
    event_broker: B,
    recording_enabled: bool,
) -> BaseGetOrCreateCallService<Cn, B> {
    repo.expect_archive_call_if_program_only()
        .returning(|_| Box::pin(async { Ok(None) }));
    let service: BaseGetOrCreateCallService<Cn> = CallServiceImpl::new(
        repo,
        MockRtcClient::new(),
        connection_service,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    let service = if recording_enabled {
        service.with_egress(EgressS3Config {
            bucket: "recordings".to_string(),
            region: "us-east-1".to_string(),
            access_key: "access-key".to_string(),
            secret: "secret".to_string(),
        })
    } else {
        service
    };

    service.with_event_broker(event_broker)
}

async fn get_or_create_call(
    scenario: GetOrCreateScenario,
    created_by: &str,
    broker: RecordingEventBroker,
    recording_enabled: bool,
) -> Result<crate::domain::models::CallTokenResponse, CallError> {
    let call = started_event_call(created_by);
    let repo = mock_get_or_create_repo(scenario, call);
    let service =
        build_get_or_create_service(repo, StubConnectionService, broker, recording_enabled);

    let mut completed = None;
    if matches!(scenario, GetOrCreateScenario::CreatorWins) && recording_enabled {
        let (sent, received) = tokio::sync::oneshot::channel();
        let mut background_repo = MockCallRepository::new();
        background_repo
            .expect_attach_meeting_recording()
            .times(1)
            .returning(|_, _| Box::pin(async { Ok(true) }));
        background_repo
            .expect_get_call_by_id()
            .times(1)
            .return_once(move |_| {
                Box::pin(async move {
                    sent.send(()).unwrap();
                    Ok(Some(started_event_call(STARTED_EVENT_CREATOR)))
                })
            });
        configure_repository_clone(&service.repo, background_repo);
        completed = Some(received);
    }
    let result = service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await;
    if let Some(completed) = completed {
        tokio::time::timeout(Duration::from_secs(2), completed)
            .await
            .unwrap()
            .unwrap();
    }
    result
}

/// Records and answers root requests.
struct FakeChannelThreads {
    root_fails: bool,
    roots: Arc<Mutex<Vec<Uuid>>>,
}

#[async_trait::async_trait]
impl crate::domain::ports::ChannelThreads for FakeChannelThreads {
    async fn ensure_root(&self, call_id: Uuid) -> Result<(), rootcause::Report> {
        self.roots.lock().unwrap().push(call_id);
        if self.root_fails {
            return Err(rootcause::report!("message service unavailable"));
        }
        Ok(())
    }
}

/// Start a call as the race winner and report what the repository was asked to store.
async fn start_channel_call(threads: bool, root_fails: bool) -> (Vec<Uuid>, bool) {
    let stored = Arc::new(Mutex::new(None));
    let repo = mock_get_or_create_repo_storing(
        GetOrCreateScenario::CreatorWins,
        started_event_call(STARTED_EVENT_CREATOR),
        stored.clone(),
    );
    let roots = Arc::new(Mutex::new(Vec::new()));
    let service = build_get_or_create_service(
        repo,
        StubConnectionService,
        RecordingEventBroker::default(),
        false,
    );
    let service = if threads {
        service.with_channel_threads(Arc::new(FakeChannelThreads {
            root_fails,
            roots: roots.clone(),
        }))
    } else {
        service
    };

    service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await
        .unwrap();

    let stored = stored.lock().unwrap().unwrap();
    let roots = roots.lock().unwrap().clone();
    (roots, stored)
}

#[tokio::test]
async fn a_channel_call_gets_a_thread_with_its_root() {
    let (roots, stored) = start_channel_call(true, false).await;

    assert!(stored);
    assert_eq!(roots, [STARTED_EVENT_CALL_ID]);
}

#[tokio::test]
async fn a_service_without_channel_threads_keeps_the_calls_own_chat() {
    let (roots, stored) = start_channel_call(false, false).await;

    assert!(!stored);
    assert!(roots.is_empty());
}

#[tokio::test]
async fn a_failed_root_never_stops_the_call() {
    let (roots, stored) = start_channel_call(true, true).await;

    assert!(stored);
    assert_eq!(roots, [STARTED_EVENT_CALL_ID]);
}

#[tokio::test]
async fn get_or_create_call_publishes_started_event() {
    let broker = RecordingEventBroker::default();

    let response = get_or_create_call(
        GetOrCreateScenario::CreatorWins,
        STARTED_EVENT_CREATOR,
        broker.clone(),
        true,
    )
    .await
    .expect("call creation succeeds");

    assert!(response.started);

    assert_eq!(response.call_id, STARTED_EVENT_CALL_ID);
    let events = broker.events();
    let [published, attendance] = events.as_slice() else {
        panic!("expected a start and an attendance event")
    };
    assert_eq!(attendance.key, STARTED_EVENT_CALL_ID.to_string());
    assert_eq!(
        attendance.envelope["event_type"],
        "call.list_viewers_updated"
    );
    assert_eq!(
        attendance.envelope["metadata"],
        json!({
            "call_id": STARTED_EVENT_CALL_ID,
            "change": "updated",
            "viewers": ["macro|requester@example.com"],
        })
    );
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, STARTED_EVENT_CALL_ID.to_string());
    assert!(!published.key.starts_with("call|"));

    let event_id = published.envelope["event_id"]
        .as_str()
        .expect("event id is a string");
    Uuid::parse_str(event_id).expect("event id is a UUID");

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.started",
            "metadata": {
                "call_id": STARTED_EVENT_CALL_ID,
                "channel_id": STARTED_EVENT_CHANNEL_ID,
                "created_by": STARTED_EVENT_CREATOR,
                "created_at": "2026-07-27T18:01:02Z",
                "recording_enabled": true,
            },
        })
    );
    // The requester also produces call.answered for their own devices.
    let notifications = broker.notifications();
    let started: Vec<_> = notifications
        .iter()
        .filter(|event| event.envelope["event_type"] == "call.started")
        .collect();
    assert_eq!(started.len(), 1);
    assert_eq!(
        started[0].envelope["metadata"]["call_id"],
        json!(STARTED_EVENT_CALL_ID)
    );
}

#[tokio::test]
async fn get_or_create_call_race_loser_does_not_publish_started_event() {
    let broker = RecordingEventBroker::default();

    let response = get_or_create_call(
        GetOrCreateScenario::RaceLoses,
        STARTED_EVENT_CREATOR,
        broker.clone(),
        false,
    )
    .await
    .expect("race loser joins the winning call");

    assert!(!response.started);
    let events = broker.events();
    let [attendance] = events.as_slice() else {
        panic!("expected only an attendance event")
    };
    assert_eq!(
        attendance.envelope["event_type"],
        "call.list_viewers_updated"
    );
}

#[tokio::test]
async fn get_or_create_call_existing_call_does_not_publish_started_event() {
    let broker = RecordingEventBroker::default();

    let response = get_or_create_call(
        GetOrCreateScenario::ExistingCall,
        STARTED_EVENT_CREATOR,
        broker.clone(),
        false,
    )
    .await
    .expect("existing call can be joined");

    assert!(!response.started);
    let events = broker.events();
    let [attendance] = events.as_slice() else {
        panic!("expected only an attendance event")
    };
    assert_eq!(
        attendance.envelope["event_type"],
        "call.list_viewers_updated"
    );
}

#[tokio::test]
async fn broker_scheduling_failure_does_not_fail_call_creation() {
    let broker = RecordingEventBroker::failing();

    let response = get_or_create_call(
        GetOrCreateScenario::CreatorWins,
        STARTED_EVENT_CREATOR,
        broker.clone(),
        false,
    )
    .await
    .expect("broker failure is best-effort");

    assert_eq!(response.call_id, STARTED_EVENT_CALL_ID);
    assert!(broker.events().is_empty());
}

#[tokio::test]
async fn malformed_stored_creator_skips_only_started_event() {
    let broker = RecordingEventBroker::default();

    let response = get_or_create_call(
        GetOrCreateScenario::CreatorWins,
        "malformed-user-id",
        broker.clone(),
        false,
    )
    .await
    .expect("malformed stored creator does not fail call creation");

    assert_eq!(response.call_id, STARTED_EVENT_CALL_ID);
    let events = broker.events();
    let [attendance] = events.as_slice() else {
        panic!("expected only an attendance event")
    };
    assert_eq!(
        attendance.envelope["event_type"],
        "call.list_viewers_updated"
    );
}

#[tokio::test]
async fn get_or_create_call_sends_call_answered_to_joining_user() {
    let call = started_event_call(STARTED_EVENT_CREATOR);
    let repo = mock_get_or_create_repo(GetOrCreateScenario::ExistingCall, call);
    let connection_service = RecordingConnectionService::default();
    let service = build_get_or_create_service(
        repo,
        connection_service.clone(),
        RecordingEventBroker::default(),
        false,
    );

    service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await
        .expect("joining an existing call succeeds");

    let messages = connection_service.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one channel message")
    };
    assert_eq!(message.message_type, "call_answered");
    assert_eq!(
        message.users,
        vec![user("requester@example.com").as_ref().to_string()]
    );
    assert_eq!(
        message.message,
        json!({
            "channel_id": STARTED_EVENT_CHANNEL_ID,
            "call_id": STARTED_EVENT_CALL_ID,
            "user_id": user("requester@example.com").as_ref(),
        })
    );
}

const SWITCHED_FROM_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6e1);
const SWITCHED_FROM_ROOM: &str = "switched-from-room";

/// Existing-call join where the user is still active in another call that
/// has `remaining` participants once they leave it.
fn switching_repo(remaining: i64) -> MockCallRepository {
    let call = started_event_call(STARTED_EVENT_CREATOR);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_channel_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(call)) }));
    repo.expect_find_active_call_for_user()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some((SWITCHED_FROM_CALL_ID, None))) }));
    repo.expect_get_call_by_id().times(1).returning(|call_id| {
        let other = Call {
            id: *call_id,
            channel_id: None,
            room_name: SWITCHED_FROM_ROOM.to_string(),
            created_by: STARTED_EVENT_CREATOR.to_string(),
            created_at: started_event_timestamp(),
            egress_id: None,
            recording_stopped_at: None,
        };
        Box::pin(async move { Ok(Some(other)) })
    });
    repo.expect_remove_participant()
        .withf(|call_id, user_id| {
            *call_id == SWITCHED_FROM_CALL_ID
                && user_id.as_ref() == user("requester@example.com").as_ref()
        })
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(()) }));
    repo.expect_get_participant_count()
        .withf(|call_id| *call_id == SWITCHED_FROM_CALL_ID)
        .times(1)
        .returning(move |_| Box::pin(async move { Ok(remaining) }));
    repo.expect_set_participant_client()
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_add_participant()
        .withf(|call_id, _| *call_id == STARTED_EVENT_CALL_ID)
        .times(1)
        .returning(|call_id, user_id| {
            let participant = CallParticipant {
                call_id: *call_id,
                user_id: user_id.as_ref().to_string(),
                joined_at: started_event_timestamp(),
            };
            Box::pin(async move { Ok(participant) })
        });
    repo
}

async fn join_while_in_other_call(
    mut repo: MockCallRepository,
) -> (
    crate::domain::models::CallTokenResponse,
    Vec<(String, String)>,
) {
    repo.expect_archive_call_if_program_only()
        .returning(|_| Box::pin(async { Ok(None) }));
    let rtc_client = MockRtcClient::new();
    let removed = rtc_client.removed.clone();
    let service: BaseGetOrCreateCallService<StubConnectionService> = CallServiceImpl::new(
        repo,
        rtc_client,
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    let response = service
        .get_or_create_call(&STARTED_EVENT_CHANNEL_ID, user("requester@example.com"))
        .await
        .expect("joining switches calls instead of conflicting");
    let removed = removed.lock().unwrap().clone();
    (response, removed)
}

#[tokio::test]
async fn joining_a_call_switches_the_user_out_of_their_other_call() {
    let (response, removed) = join_while_in_other_call(switching_repo(1)).await;

    assert_eq!(response.call_id, STARTED_EVENT_CALL_ID);
    assert_eq!(
        removed,
        vec![(
            SWITCHED_FROM_ROOM.to_string(),
            user("requester@example.com").as_ref().to_string(),
        )]
    );
}

#[tokio::test]
async fn switching_out_as_the_last_participant_archives_the_other_call() {
    let mut repo = switching_repo(0);
    repo.expect_archive_call_if_empty()
        .withf(|call_id| *call_id == SWITCHED_FROM_CALL_ID)
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));

    let (response, _) = join_while_in_other_call(repo).await;

    assert_eq!(response.call_id, STARTED_EVENT_CALL_ID);
}

const RECONCILED_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6f2);
const RECONCILED_ROOM: &str = "reconciled-room";
const RECONCILED_GUEST: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6f3);

fn minutes_ago(minutes: i64) -> DateTime<Utc> {
    Utc::now() - chrono::TimeDelta::minutes(minutes)
}

/// One active call with a member and a guest, both joined `joined` ago.
fn reconcile_repo(joined: DateTime<Utc>) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_list_active_calls().times(1).returning(|| {
        let call = Call {
            id: RECONCILED_CALL_ID,
            channel_id: None,
            room_name: RECONCILED_ROOM.to_string(),
            created_by: STARTED_EVENT_CREATOR.to_string(),
            created_at: minutes_ago(30),
            egress_id: None,
            recording_stopped_at: None,
        };
        Box::pin(async move { Ok(vec![call]) })
    });
    repo.expect_get_participants()
        .times(1)
        .returning(move |call_id| {
            let participant = CallParticipant {
                call_id: *call_id,
                user_id: user("requester@example.com").as_ref().to_string(),
                joined_at: joined,
            };
            Box::pin(async move { Ok(vec![participant]) })
        });
    repo.expect_get_active_guests()
        .times(1)
        .returning(move |_| {
            Box::pin(async move { Ok(vec![(GuestId::from_uuid(RECONCILED_GUEST), joined)]) })
        });
    repo
}

fn expect_no_unconfirmed_recording_stops(repo: &mut MockCallRepository) {
    repo.expect_list_unconfirmed_recording_stops()
        .times(1)
        .returning(|| Box::pin(async { Ok(Vec::new()) }));
}

async fn reconcile(mut repo: MockCallRepository, rtc_client: MockRtcClient) {
    repo.expect_archive_call_if_program_only()
        .returning(|_| Box::pin(async { Ok(None) }));
    expect_no_unconfirmed_recording_stops(&mut repo);
    let service: BaseGetOrCreateCallService<StubConnectionService> = CallServiceImpl::new(
        repo,
        rtc_client,
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service
        .reconcile_stale_calls()
        .await
        .expect("reconciliation succeeds");
}

#[tokio::test]
async fn reconcile_marks_disconnected_people_left_and_archives_the_empty_call() {
    let mut repo = reconcile_repo(minutes_ago(10));
    repo.expect_remove_participant()
        .withf(|call_id, user_id| {
            *call_id == RECONCILED_CALL_ID
                && user_id.as_ref() == user("requester@example.com").as_ref()
        })
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(()) }));
    repo.expect_reconcile_guest()
        .withf(|call_id, guest_id, joined| {
            *call_id == RECONCILED_CALL_ID
                && *guest_id == GuestId::from_uuid(RECONCILED_GUEST)
                && !joined
        })
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_get_participant_count()
        .times(1)
        .returning(|_| Box::pin(async { Ok(0) }));
    repo.expect_archive_call_if_empty()
        .withf(|call_id| *call_id == RECONCILED_CALL_ID)
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));

    // Only the transcription agent is left in the room.
    reconcile(
        repo,
        MockRtcClient::new().with_room(RECONCILED_ROOM, &["agent-transcriber"]),
    )
    .await;
}

#[tokio::test]
async fn reconcile_keeps_people_still_connected_to_the_room() {
    let mut repo = reconcile_repo(minutes_ago(10));
    repo.expect_get_participant_count()
        .times(1)
        .returning(|_| Box::pin(async { Ok(2) }));

    let guest_identity = GuestId::from_uuid(RECONCILED_GUEST).to_string();
    reconcile(
        repo,
        MockRtcClient::new().with_room(
            RECONCILED_ROOM,
            &[user("requester@example.com").as_ref(), &guest_identity],
        ),
    )
    .await;
}

#[tokio::test]
async fn reconcile_gives_recent_joiners_time_to_connect() {
    let mut repo = reconcile_repo(minutes_ago(0));
    repo.expect_get_participant_count()
        .times(1)
        .returning(|_| Box::pin(async { Ok(2) }));

    // The room is gone, but both people joined moments ago.
    reconcile(repo, MockRtcClient::new()).await;
}

const ARCHIVED_EVENT_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6d8);
const ARCHIVED_EVENT_CHANNEL_ID: Uuid = Uuid::from_u128(0x4f6f8b0a_6f9f_4a3f_9c3a_2b1e5d4c7a91);
const ARCHIVED_EVENT_ROOM_NAME: &str = "archived-event-room";
const ARCHIVED_EVENT_CREATOR: &str = "macro|archiver@example.com";
const ARCHIVED_EVENT_JOINER: &str = "macro|joiner@example.com";
const ARCHIVED_EVENT_PARTICIPANT: &str = "participant@example.com";
const RECORDING_READY_EGRESS_ID: &str = "recording-ready-egress";
const RECORDING_READY_FILE_URL: &str =
    "https://recordings.example.com/calls/0198a1b2-c3d4-7e5f-8061-728394a5b6d8/recording.mp4";
const RECORDING_READY_KEY: &str = "0198a1b2-c3d4-7e5f-8061-728394a5b6d8/recording.mp4";

fn archived_event_started_at() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-07-27T18:01:02Z")
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

fn archived_event_ended_at() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-07-27T18:04:05Z")
        .expect("valid timestamp")
        .with_timezone(&Utc)
}

fn active_call_for_archived_event(created_by: &str, egress_id: Option<&str>) -> Call {
    Call {
        id: ARCHIVED_EVENT_CALL_ID,
        channel_id: Some(ARCHIVED_EVENT_CHANNEL_ID),
        room_name: ARCHIVED_EVENT_ROOM_NAME.to_string(),
        created_by: created_by.to_string(),
        created_at: archived_event_started_at(),
        egress_id: egress_id.map(str::to_string),
        recording_stopped_at: None,
    }
}

fn archived_call_for_event(
    created_by: &str,
    participants: &[&str],
    has_recording: bool,
) -> ArchivedCall {
    ArchivedCall {
        channel_thread: false,
        call_id: ARCHIVED_EVENT_CALL_ID,
        channel_id: Some(ARCHIVED_EVENT_CHANNEL_ID),
        created_by: created_by.to_string(),
        started_at: archived_event_started_at(),
        ended_at: archived_event_ended_at(),
        duration_ms: 183_000,
        has_recording,
        participants: participants.iter().map(ToString::to_string).collect(),
    }
}

fn egress_ended_rtc_client(egress_id: Option<&str>, file_url: Option<&str>) -> MockCallRtcClient {
    let event = CallWebhookEvent {
        guest_identity: None,
        event: "egress_ended".to_string(),
        id: "egress-ended-event-id".to_string(),
        room_name: None,
        participant_identity: None,
        bot_identity: None,
        egress_id: egress_id.map(str::to_string),
        file_url: file_url.map(str::to_string),
        created_at: 1_775_000_000,
    };
    let mut rtc_client = MockCallRtcClient::new();
    rtc_client
        .expect_receive_webhook()
        .times(1)
        .return_once(move |body, auth_token| {
            assert_eq!(body, "webhook-body");
            assert_eq!(auth_token, "webhook-token");
            Ok(event)
        });
    rtc_client
}

fn webhook_rtc_client(
    event_type: &str,
    participant_identity: Option<&'static str>,
) -> MockCallRtcClient {
    let event = CallWebhookEvent {
        guest_identity: None,
        event: event_type.to_string(),
        id: format!("{event_type}-event-id"),
        room_name: Some(ARCHIVED_EVENT_ROOM_NAME.to_string()),
        participant_identity: participant_identity.map(|email| user(email).into_owned()),
        bot_identity: None,
        egress_id: None,
        file_url: None,
        created_at: 1_775_000_000,
    };
    let mut rtc_client = MockCallRtcClient::new();
    rtc_client
        .expect_receive_webhook()
        .times(1)
        .return_once(move |body, auth_token| {
            assert_eq!(body, "webhook-body");
            assert_eq!(auth_token, "webhook-token");
            Ok(event)
        });
    rtc_client
}

type BaseWebhookCallService<Cn> = CallServiceImpl<
    MockCallRepository,
    MockCallRtcClient,
    Cn,
    NoOpEntityAccessService,
    StubNotificationIngress,
    StubRecordingStorage,
    NoopCallSummarizer,
>;

fn build_webhook_service(
    repo: MockCallRepository,
    rtc_client: MockCallRtcClient,
    event_broker: RecordingEventBroker,
) -> impl CallService + messages::domain::service::guest_chat::GuestCallAuthorizer {
    build_webhook_service_with_connection(repo, rtc_client, StubConnectionService, event_broker)
}

fn build_webhook_service_with_connection<Cn: ConnectionService>(
    mut repo: MockCallRepository,
    rtc_client: MockCallRtcClient,
    connection_service: Cn,
    event_broker: RecordingEventBroker,
) -> impl CallService + messages::domain::service::guest_chat::GuestCallAuthorizer {
    repo.expect_archive_call_if_program_only()
        .returning(|_| Box::pin(async { Ok(None) }));
    let service: BaseWebhookCallService<Cn> = CallServiceImpl::new(
        repo,
        rtc_client,
        connection_service,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service.with_event_broker(event_broker)
}

fn assert_archived_event(
    event_broker: &RecordingEventBroker,
    archive_reason: &str,
    participant_count: usize,
    participants: &[&str],
    has_recording: bool,
) {
    let events = event_broker.events();
    let [published] = events.as_slice() else {
        panic!("expected exactly one call event")
    };
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, ARCHIVED_EVENT_CALL_ID.to_string());

    let event_id = published.envelope["event_id"]
        .as_str()
        .expect("event id is a string");
    Uuid::parse_str(event_id).expect("event id is a UUID");

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.record_archived",
            "metadata": {
                "call_id": ARCHIVED_EVENT_CALL_ID,
                "channel_id": ARCHIVED_EVENT_CHANNEL_ID,
                "created_by": ARCHIVED_EVENT_CREATOR,
                "started_at": "2026-07-27T18:01:02Z",
                "ended_at": "2026-07-27T18:04:05Z",
                "duration_ms": 183_000,
                "participant_count": participant_count,
                "participants": participants,
                "has_recording": has_recording,
                "archive_reason": archive_reason,
                "channel_thread": false,
            },
        })
    );
}

#[tokio::test]
async fn participant_left_publishes_last_participant_archived_event() {
    let active_call = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let archived_call = archived_call_for_event(
        ARCHIVED_EVENT_CREATOR,
        &[ARCHIVED_EVENT_CREATOR, ARCHIVED_EVENT_JOINER],
        false,
    );
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |room_name| {
            assert_eq!(room_name, ARCHIVED_EVENT_ROOM_NAME);
            Box::pin(async move { Ok(Some(active_call)) })
        });
    repo.expect_remove_participant()
        .times(1)
        .returning(|call_id, participant_identity| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            assert_eq!(
                participant_identity.as_ref(),
                user(ARCHIVED_EVENT_PARTICIPANT).as_ref()
            );
            Box::pin(async { Ok(()) })
        });
    repo.expect_get_participant_count()
        .times(1)
        .returning(|call_id| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            Box::pin(async { Ok(0) })
        });
    repo.expect_archive_call_if_empty()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(archived_call)) })
        });

    let mut rtc_client = webhook_rtc_client("participant_left", Some(ARCHIVED_EVENT_PARTICIPANT));
    rtc_client
        .expect_delete_room()
        .times(1)
        .returning(|room_name| {
            assert_eq!(room_name, ARCHIVED_EVENT_ROOM_NAME);
            Box::pin(async { Ok(()) })
        });
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("participant-left webhook succeeds");

    assert_archived_event(
        &event_broker,
        "last_participant_left",
        2,
        &[ARCHIVED_EVENT_CREATOR, ARCHIVED_EVENT_JOINER],
        false,
    );
}

#[tokio::test]
async fn room_finished_publishes_room_finished_archived_event() {
    let active_call = active_call_for_archived_event(
        "macro|stale-active-creator@example.com",
        Some("archived-event-egress"),
    );
    let archived_call = archived_call_for_event(
        ARCHIVED_EVENT_CREATOR,
        &[
            ARCHIVED_EVENT_CREATOR,
            ARCHIVED_EVENT_JOINER,
            "malformed-participant",
        ],
        true,
    );
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |room_name| {
            assert_eq!(room_name, ARCHIVED_EVENT_ROOM_NAME);
            Box::pin(async move { Ok(Some(active_call)) })
        });
    repo.expect_archive_call()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            Box::pin(async move { Ok(archived_call) })
        });

    let rtc_client = webhook_rtc_client("room_finished", None);
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("room-finished webhook succeeds");

    // A malformed stored participant still counts, but is left off the list.
    assert_archived_event(
        &event_broker,
        "room_finished",
        3,
        &[ARCHIVED_EVENT_CREATOR, ARCHIVED_EVENT_JOINER],
        true,
    );
}

#[tokio::test]
async fn failed_archive_does_not_publish_archived_event() {
    let active_call = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active_call)) }));
    repo.expect_archive_call().times(1).returning(|_| {
        Box::pin(async { Err(CallError::Internal(anyhow::anyhow!("archive failed"))) })
    });

    let rtc_client = webhook_rtc_client("room_finished", None);
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    assert!(
        service
            .process_webhook_event("webhook-body", "webhook-token")
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn malformed_archived_creator_skips_event_without_undoing_archival() {
    let active_call = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let archived_call =
        archived_call_for_event("malformed-user-id", &[ARCHIVED_EVENT_CREATOR], false);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active_call)) }));
    repo.expect_archive_call()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(archived_call) }));

    let rtc_client = webhook_rtc_client("room_finished", None);
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("malformed creator does not undo archival");
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn participant_joined_webhook_sends_call_answered_to_answering_user() {
    let active_call = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |room_name| {
            assert_eq!(room_name, ARCHIVED_EVENT_ROOM_NAME);
            Box::pin(async move { Ok(Some(active_call)) })
        });
    repo.expect_set_participant_client()
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_add_participant()
        .times(1)
        .returning(|call_id, participant_identity| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            assert_eq!(
                participant_identity.as_ref(),
                user(ARCHIVED_EVENT_PARTICIPANT).as_ref()
            );
            let participant = CallParticipant {
                call_id: *call_id,
                user_id: participant_identity.as_ref().to_string(),
                joined_at: archived_event_started_at(),
            };
            Box::pin(async move { Ok(participant) })
        });

    let rtc_client = webhook_rtc_client("participant_joined", Some(ARCHIVED_EVENT_PARTICIPANT));
    let connection_service = RecordingConnectionService::default();
    let service = build_webhook_service_with_connection(
        repo,
        rtc_client,
        connection_service.clone(),
        RecordingEventBroker::default(),
    );

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("participant-joined webhook succeeds");

    let messages = connection_service.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one channel message")
    };
    assert_eq!(message.message_type, "call_answered");
    assert_eq!(
        message.users,
        vec![user(ARCHIVED_EVENT_PARTICIPANT).as_ref().to_string()]
    );
    assert_eq!(
        message.message,
        json!({
            "channel_id": ARCHIVED_EVENT_CHANNEL_ID,
            "call_id": ARCHIVED_EVENT_CALL_ID,
            "user_id": user(ARCHIVED_EVENT_PARTICIPANT).as_ref(),
        })
    );
}

#[tokio::test]
async fn participant_joined_webhook_skips_call_answered_on_state_drift() {
    let active_call = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active_call)) }));
    repo.expect_set_participant_client()
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_add_participant()
        .times(1)
        .returning(|_, _| Box::pin(async { Err(AddParticipantError::UserAlreadyActive) }));

    let rtc_client = webhook_rtc_client("participant_joined", Some(ARCHIVED_EVENT_PARTICIPANT));
    let connection_service = RecordingConnectionService::default();
    let service = build_webhook_service_with_connection(
        repo,
        rtc_client,
        connection_service.clone(),
        RecordingEventBroker::default(),
    );

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("state drift does not fail the webhook");

    assert!(connection_service.messages().is_empty());
}

fn assert_recording_ready_event(event_broker: &RecordingEventBroker) {
    let events = event_broker.events();
    let [published] = events.as_slice() else {
        panic!("expected exactly one recording-ready event")
    };
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, ARCHIVED_EVENT_CALL_ID.to_string());

    let event_id = published.envelope["event_id"]
        .as_str()
        .expect("event id is a string");
    Uuid::parse_str(event_id).expect("event id is a UUID");

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.recording_ready",
            "metadata": {
                "call_id": ARCHIVED_EVENT_CALL_ID,
                "channel_id": ARCHIVED_EVENT_CHANNEL_ID,
            },
        })
    );
    assert!(!published.envelope.to_string().contains(RECORDING_READY_KEY));
    let notifications = event_broker.notifications();
    assert_eq!(notifications.len(), 1);
    assert_eq!(
        notifications[0].envelope["event_type"],
        "call.recording_ready"
    );
    assert_eq!(
        notifications[0].envelope["metadata"],
        json!({ "call_id": ARCHIVED_EVENT_CALL_ID })
    );
}

#[tokio::test]
async fn archived_egress_ended_publishes_recording_ready_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_egress_id()
        .times(1)
        .returning(|egress_id| {
            assert_eq!(egress_id, RECORDING_READY_EGRESS_ID);
            Box::pin(async {
                Ok(Some((
                    ARCHIVED_EVENT_CALL_ID,
                    Some(ARCHIVED_EVENT_CHANNEL_ID),
                )))
            })
        });
    repo.expect_set_recording_key()
        .times(1)
        .returning(|call_id, recording_key| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            assert_eq!(recording_key, RECORDING_READY_KEY);
            Box::pin(async { Ok(()) })
        });
    let rtc_client = egress_ended_rtc_client(
        Some(RECORDING_READY_EGRESS_ID),
        Some(RECORDING_READY_FILE_URL),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("archived egress-ended webhook succeeds");

    assert_recording_ready_event(&event_broker);
}

#[tokio::test]
async fn active_egress_ended_does_not_publish_recording_ready_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_egress_id()
        .times(1)
        .returning(|egress_id| {
            assert_eq!(egress_id, RECORDING_READY_EGRESS_ID);
            Box::pin(async { Ok(None) })
        });
    repo.expect_set_active_call_recording_key()
        .times(1)
        .returning(|egress_id, recording_key| {
            assert_eq!(egress_id, RECORDING_READY_EGRESS_ID);
            assert_eq!(recording_key, RECORDING_READY_KEY);
            Box::pin(async { Ok(true) })
        });
    let rtc_client = egress_ended_rtc_client(
        Some(RECORDING_READY_EGRESS_ID),
        Some(RECORDING_READY_FILE_URL),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("active egress-ended webhook succeeds");

    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn egress_ended_with_missing_fields_does_not_publish_recording_ready_event() {
    for (egress_id, file_url) in [
        (None, Some(RECORDING_READY_FILE_URL)),
        (Some(RECORDING_READY_EGRESS_ID), None),
    ] {
        let repo = MockCallRepository::new();
        let rtc_client = egress_ended_rtc_client(egress_id, file_url);
        let event_broker = RecordingEventBroker::default();
        let service = build_webhook_service(repo, rtc_client, event_broker.clone());

        service
            .process_webhook_event("webhook-body", "webhook-token")
            .await
            .expect("incomplete egress-ended webhook is ignored");

        assert!(event_broker.events().is_empty());
    }
}

#[tokio::test]
async fn unknown_egress_ended_does_not_publish_recording_ready_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_egress_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_set_active_call_recording_key()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let rtc_client = egress_ended_rtc_client(
        Some(RECORDING_READY_EGRESS_ID),
        Some(RECORDING_READY_FILE_URL),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .expect("unknown egress-ended webhook is ignored");

    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn failed_recording_key_persistence_does_not_publish_recording_ready_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_egress_id()
        .times(1)
        .returning(|_| {
            Box::pin(async {
                Ok(Some((
                    ARCHIVED_EVENT_CALL_ID,
                    Some(ARCHIVED_EVENT_CHANNEL_ID),
                )))
            })
        });
    repo.expect_set_recording_key()
        .times(1)
        .returning(|_, _| Box::pin(async { Err(anyhow::anyhow!("recording key write failed")) }));
    let rtc_client = egress_ended_rtc_client(
        Some(RECORDING_READY_EGRESS_ID),
        Some(RECORDING_READY_FILE_URL),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc_client, event_broker.clone());

    assert!(
        service
            .process_webhook_event("webhook-body", "webhook-token")
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());
}

const MUTATED_EVENT_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6e9);
const MUTATED_EVENT_CHANNEL_ID: Uuid = Uuid::from_u128(0x5f6f8b0a_6f9f_4a3f_9c3a_2b1e5d4c7a92);
const MUTATED_EVENT_ACTOR: &str = "macro|editor@example.com";

fn call_record_for_mutation() -> CallRecord {
    CallRecord {
        discussion: crate::domain::models::CallDiscussion::CallChat {
            call_id: Uuid::nil(),
        },
        call_id: MUTATED_EVENT_CALL_ID,
        channel_id: Some(MUTATED_EVENT_CHANNEL_ID),
        room_name: Some("mutation-event-room".to_string()),
        created_by: "macro|creator@example.com".to_string(),
        started_at: archived_event_started_at(),
        ended_at: Some(archived_event_ended_at()),
        duration_ms: Some(183_000),
        egress_id: None,
        recording_started_at: None,
        recording_key: None,
        preview_key: None,
        recording_url: None,
        recording_preview_url: None,
        channel_name: None,
        custom_name: None,
        summary: None,
        team_share_access_level: None,
        share_with_team: false,
        recording_stopped: false,
        is_active: false,
        status: None,
        user_access_level: None,
        viewer_has_declined: false,
        participants: Vec::new(),
        guests: Vec::new(),
        transcript: Vec::new(),
        source: None,
    }
}

fn authenticated_mutation_receipt() -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("editor@example.com"),
        &MUTATED_EVENT_CALL_ID.to_string(),
        EntityType::Call,
    )
}

fn internal_mutation_receipt() -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_internal_user(
        &MUTATED_EVENT_CALL_ID.to_string(),
        EntityType::Call,
    )
}

type BaseMutationCallService = CallServiceImpl<
    MockCallRepository,
    MockRtcClient,
    StubConnectionService,
    NoOpEntityAccessService,
    StubNotificationIngress,
    StubRecordingStorage,
    NoopCallSummarizer,
>;

fn build_mutation_service(
    repo: MockCallRepository,
    event_broker: RecordingEventBroker,
) -> impl CallService
+ DeleteEntityPermanently<Receipt = EditAccessLevel>
+ UpdateEntitySharePolicy<Receipt = EditAccessLevel> {
    let service: BaseMutationCallService = CallServiceImpl::new(
        repo,
        MockRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service.with_event_broker(event_broker)
}

fn assert_updated_event(
    event_broker: &RecordingEventBroker,
    actor_user_id: Option<&str>,
    custom_name: Option<&str>,
    share_with_team: Option<bool>,
) {
    let events = event_broker.events();
    let [published] = events.as_slice() else {
        panic!("expected exactly one call event")
    };
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, MUTATED_EVENT_CALL_ID.to_string());

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.record_updated",
            "metadata": {
                "call_id": MUTATED_EVENT_CALL_ID,
                "channel_id": MUTATED_EVENT_CHANNEL_ID,
                "actor_user_id": actor_user_id,
                "custom_name": custom_name,
                "share_with_team": share_with_team,
            },
        })
    );
}

fn assert_deleted_event(event_broker: &RecordingEventBroker) {
    let events = event_broker.events();
    let [published] = events.as_slice() else {
        panic!("expected exactly one call event")
    };
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, MUTATED_EVENT_CALL_ID.to_string());

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.record_deleted",
            "metadata": {
                "call_id": MUTATED_EVENT_CALL_ID,
                "channel_id": MUTATED_EVENT_CHANNEL_ID,
                "actor_user_id": MUTATED_EVENT_ACTOR,
            },
        })
    );
}

// -- get_active_calls ---------------------------------------------------------

#[tokio::test]
async fn get_active_calls_maps_repo_rows_into_response() {
    let summary = ActiveCallSummary {
        call_id: MUTATED_EVENT_CALL_ID,
        channel_id: MUTATED_EVENT_CHANNEL_ID,
        created_by: "macro|user-a@test.com".to_string(),
        created_at: started_event_timestamp(),
        participant_count: 2,
    };
    let mut repo = MockCallRepository::new();
    repo.expect_get_active_calls_for_user()
        .times(1)
        .return_once(move |user_id| {
            assert_eq!(user_id.as_ref(), "macro|viewer@example.com");
            Box::pin(async move { Ok(vec![summary]) })
        });
    let service = build_mutation_service(repo, RecordingEventBroker::default());

    let response = service
        .get_active_calls(user("viewer@example.com"))
        .await
        .expect("get_active_calls should succeed");

    assert_eq!(response.calls.len(), 1);
    assert_eq!(response.calls[0].call_id, MUTATED_EVENT_CALL_ID);
    assert_eq!(response.calls[0].channel_id, MUTATED_EVENT_CHANNEL_ID);
    assert_eq!(response.calls[0].participant_count, 2);
}

#[tokio::test]
async fn get_active_calls_wraps_repo_error_as_internal() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_active_calls_for_user()
        .times(1)
        .returning(|_| Box::pin(async { Err(anyhow::anyhow!("db down")) }));
    let service = build_mutation_service(repo, RecordingEventBroker::default());

    let err = service
        .get_active_calls(user("viewer@example.com"))
        .await
        .expect_err("repo failure should surface");

    assert!(matches!(err, CallError::Internal(_)));
}

/// Repo for edits that carry no team-share input: facts are never loaded
/// (there is no `get_team_share_facts` expectation) and no command is forwarded.
fn mock_edit_repo(
    record: Option<CallRecord>,
    expected_custom_name: Option<&'static str>,
    expect_share_permission: bool,
    patch_result: Result<(), CallError>,
) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { Ok(record) })
        });
    repo.expect_patch_call_record()
        .times(1)
        .return_once(move |call_id, args| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            assert_eq!(args.custom_name.as_deref(), expected_custom_name);
            assert!(args.team_share.is_none());
            assert!(args.live_share_with_team.is_none());
            assert_eq!(args.share_permission.is_some(), expect_share_permission);
            Box::pin(async move { patch_result })
        });
    repo
}

#[tokio::test]
async fn edit_call_record_publishes_updated_event() {
    let repo = mock_edit_repo(
        Some(call_record_for_mutation()),
        Some("Weekly sync"),
        false,
        Ok(()),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            authenticated_mutation_receipt(),
            EditCallRecordRequest {
                share_permission: None,
                share_with_team: None,
                custom_name: Some("Weekly sync".to_string()),
            },
        )
        .await
        .expect("rename succeeds");

    assert_updated_event(
        &event_broker,
        Some(MUTATED_EVENT_ACTOR),
        Some("Weekly sync"),
        None,
    );
}

#[tokio::test]
async fn edit_call_record_publishes_updated_event_when_name_is_cleared() {
    let repo = mock_edit_repo(Some(call_record_for_mutation()), Some(""), false, Ok(()));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            authenticated_mutation_receipt(),
            EditCallRecordRequest {
                share_permission: None,
                share_with_team: None,
                custom_name: Some(String::new()),
            },
        )
        .await
        .expect("clearing the name succeeds");

    assert_updated_event(&event_broker, Some(MUTATED_EVENT_ACTOR), Some(""), None);
}

#[tokio::test]
async fn edit_call_record_publishes_updated_event_for_share_permission_only() {
    let repo = mock_edit_repo(Some(call_record_for_mutation()), None, true, Ok(()));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            authenticated_mutation_receipt(),
            EditCallRecordRequest {
                share_permission: Some(
                    models_permissions::share_permission::UpdateSharePermissionRequestV2 {
                        link_share: Some(Some(
                            models_permissions::share_permission::LinkShare::Public,
                        )),
                        link_share_access_level: None,
                        team_share_access_level: None,
                        channel_share_permissions: None,
                    },
                ),
                share_with_team: None,
                custom_name: None,
            },
        )
        .await
        .expect("share-permission update succeeds");

    assert_updated_event(&event_broker, Some(MUTATED_EVENT_ACTOR), None, None);
    assert!(
        !event_broker.events()[0]
            .envelope
            .to_string()
            .contains("share_permission")
    );
}

#[tokio::test]
async fn edit_call_record_publishes_updated_event_without_an_internal_actor() {
    let repo = mock_edit_repo(
        Some(call_record_for_mutation()),
        Some("Internal rename"),
        false,
        Ok(()),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            internal_mutation_receipt(),
            EditCallRecordRequest {
                share_permission: None,
                share_with_team: None,
                custom_name: Some("Internal rename".to_string()),
            },
        )
        .await
        .expect("internal edit succeeds");

    assert_updated_event(&event_broker, None, Some("Internal rename"), None);
}

#[tokio::test]
async fn edit_call_record_skips_updated_event_for_unknown_record() {
    let repo = mock_edit_repo(None, Some("Unknown"), false, Ok(()));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            authenticated_mutation_receipt(),
            EditCallRecordRequest {
                share_permission: None,
                share_with_team: None,
                custom_name: Some("Unknown".to_string()),
            },
        )
        .await
        .expect("unknown record edit remains idempotent");

    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn failed_edit_call_record_does_not_publish_updated_event() {
    let repo = mock_edit_repo(
        Some(call_record_for_mutation()),
        Some("Failed rename"),
        false,
        Err(CallError::Internal(anyhow::anyhow!("patch failed"))),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    assert!(
        service
            .edit_call_record(
                authenticated_mutation_receipt(),
                EditCallRecordRequest {
                    share_permission: None,
                    share_with_team: None,
                    custom_name: Some("Failed rename".to_string()),
                },
            )
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());
}

// -- team sharing -------------------------------------------------------------

const CREATOR: &str = "macro|creator@example.com";
const CREATOR_TEAM_ID: Uuid = Uuid::from_u128(42);

fn team_share_facts() -> TeamShareFacts {
    TeamShareFacts {
        entity: EntityType::Call.with_entity_string(MUTATED_EVENT_CALL_ID.to_string()),
        owner: user("creator@example.com").into(),
        owner_team_id: Some(CREATOR_TEAM_ID),
        current: None,
        revision: 0,
    }
}

/// The persisted creator, acting with the same effective Edit access the
/// channel members in `authenticated_mutation_receipt` have.
fn creator_mutation_receipt() -> EntityAccessReceipt<EditAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("creator@example.com"),
        &MUTATED_EVENT_CALL_ID.to_string(),
        EntityType::Call,
    )
}

fn team_share_request(level: Option<AccessLevel>) -> UpdateSharePermissionRequestV2 {
    UpdateSharePermissionRequestV2 {
        link_share: None,
        link_share_access_level: None,
        team_share_access_level: Some(level),
        channel_share_permissions: None,
    }
}

fn team_edit(
    share_permission: Option<UpdateSharePermissionRequestV2>,
    share_with_team: Option<bool>,
) -> EditCallRecordRequest {
    EditCallRecordRequest {
        share_permission,
        share_with_team,
        custom_name: None,
    }
}

/// Repo that serves `facts` once, returns `record`, and asserts the command
/// forwarded to `patch_call_record` targets `expected_target` (`None` = clear).
fn mock_team_share_repo(
    facts: TeamShareFacts,
    record: CallRecord,
    expected_target: Option<TeamShareLevel>,
) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_team_share_facts()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { Ok(facts) })
        });
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(record)) }));
    repo.expect_patch_call_record()
        .times(1)
        .returning(move |call_id, args| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            assert!(args.live_share_with_team.is_none());
            let command = args
                .team_share
                .as_ref()
                .expect("team-share command forwarded to the repository");
            assert_eq!(command.target().map(|grant| grant.level), expected_target);
            assert_eq!(command.next_revision(), 1);
            Box::pin(async { Ok(()) })
        });
    repo
}

/// The archived record every canonical edit starts by loading.
fn expect_archived_record(repo: &mut MockCallRepository) {
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(call_record_for_mutation())) }));
}

#[tokio::test]
async fn creator_sets_team_view_and_publishes_committed_flag() {
    // Archived record: no participant notification is sent (no
    // `get_participants` expectation, so a call would panic).
    let repo = mock_team_share_repo(
        team_share_facts(),
        call_record_for_mutation(),
        Some(TeamShareLevel::View),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            creator_mutation_receipt(),
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
        )
        .await
        .expect("the creator may share with the team");

    assert_updated_event(&event_broker, Some(CREATOR), None, Some(true));
}

#[tokio::test]
async fn creator_clears_team_share_with_explicit_null() {
    let mut facts = team_share_facts();
    facts.current = Some(TeamShareGrant {
        team_id: CREATOR_TEAM_ID,
        level: TeamShareLevel::View,
    });
    let repo = mock_team_share_repo(facts, call_record_for_mutation(), None);
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .edit_call_record(
            creator_mutation_receipt(),
            team_edit(Some(team_share_request(None)), None),
        )
        .await
        .expect("the creator may revoke team sharing");

    assert_updated_event(&event_broker, Some(CREATOR), None, Some(false));
}

#[tokio::test]
async fn legacy_share_with_team_alias_maps_to_view_and_clear() {
    for (enabled, current, expected) in [
        (true, None, Some(TeamShareLevel::View)),
        (false, Some(TeamShareLevel::View), None),
    ] {
        let mut facts = team_share_facts();
        facts.current = current.map(|level| TeamShareGrant {
            team_id: CREATOR_TEAM_ID,
            level,
        });
        let repo = mock_team_share_repo(facts, call_record_for_mutation(), expected);
        let event_broker = RecordingEventBroker::default();
        let service = build_mutation_service(repo, event_broker.clone());

        service
            .edit_call_record(creator_mutation_receipt(), team_edit(None, Some(enabled)))
            .await
            .unwrap_or_else(|error| panic!("shareWithTeam={enabled}: {error}"));

        assert_updated_event(&event_broker, Some(CREATOR), None, Some(enabled));
    }
}

#[tokio::test]
async fn team_share_rejects_non_view_levels_before_loading_facts() {
    for level in [AccessLevel::Comment, AccessLevel::Edit, AccessLevel::Owner] {
        // No facts or patch expectations: the view cap is checked before the
        // canonical facts are loaded or anything is written.
        let mut repo = MockCallRepository::new();
        expect_archived_record(&mut repo);
        let event_broker = RecordingEventBroker::default();
        let service = build_mutation_service(repo, event_broker.clone());

        let error = service
            .edit_call_record(
                creator_mutation_receipt(),
                team_edit(Some(team_share_request(Some(level))), None),
            )
            .await
            .unwrap_err();

        assert!(matches!(error, CallError::InvalidRequest(_)), "{level:?}");
        assert!(event_broker.events().is_empty());
    }
}

#[tokio::test]
async fn team_share_by_non_creator_is_forbidden_without_writes() {
    // The editor receipt carries effective Edit access (a channel member) and
    // the internal receipt has no acting user; neither may share the call,
    // through the explicit level or the legacy alias.
    for receipt in [
        authenticated_mutation_receipt(),
        internal_mutation_receipt(),
    ] {
        for request in [
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
            team_edit(None, Some(true)),
        ] {
            let mut repo = MockCallRepository::new();
            expect_archived_record(&mut repo);
            repo.expect_get_team_share_facts()
                .times(1)
                .returning(|_| Box::pin(async { Ok(team_share_facts()) }));
            let event_broker = RecordingEventBroker::default();
            let service = build_mutation_service(repo, event_broker.clone());

            let error = service
                .edit_call_record(receipt.clone(), request)
                .await
                .unwrap_err();

            assert!(matches!(error, CallError::Forbidden(_)));
            assert!(event_broker.events().is_empty());
        }
    }
}

#[tokio::test]
async fn team_share_rejects_missing_team_and_contradictory_inputs() {
    // A creator without a team cannot enable sharing.
    let mut repo = MockCallRepository::new();
    expect_archived_record(&mut repo);
    repo.expect_get_team_share_facts().times(1).returning(|_| {
        let mut facts = team_share_facts();
        facts.owner_team_id = None;
        Box::pin(async move { Ok(facts) })
    });
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());
    let error = service
        .edit_call_record(
            creator_mutation_receipt(),
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, CallError::InvalidRequest(_)));
    assert!(event_broker.events().is_empty());

    // An explicit clear and the legacy enable disagree.
    let mut repo = MockCallRepository::new();
    expect_archived_record(&mut repo);
    repo.expect_get_team_share_facts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(team_share_facts()) }));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());
    let error = service
        .edit_call_record(
            creator_mutation_receipt(),
            team_edit(Some(team_share_request(None)), Some(true)),
        )
        .await
        .unwrap_err();
    assert!(matches!(error, CallError::InvalidRequest(_)));
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn team_share_repo_conflict_publishes_nothing() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_team_share_facts()
        .times(1)
        .returning(|_| Box::pin(async { Ok(team_share_facts()) }));
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(call_record_for_mutation())) }));
    repo.expect_patch_call_record()
        .times(1)
        .returning(|_, _| Box::pin(async { Err(CallError::Conflict("stale".to_string())) }));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    let error = service
        .edit_call_record(
            creator_mutation_receipt(),
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
        )
        .await
        .unwrap_err();

    assert!(matches!(error, CallError::Conflict(_)));
    assert!(event_broker.events().is_empty());
}

// -- live calls: the pending toggle -------------------------------------------

fn live_record() -> CallRecord {
    let mut record = call_record_for_mutation();
    record.is_active = true;
    record
}

/// Repo for a live call: no canonical facts are loaded (there is no
/// `get_team_share_facts` expectation) and the patch carries the pending
/// toggle instead of a command.
fn mock_live_edit_repo(expected_toggle: bool) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(live_record())) }));
    repo.expect_patch_call_record()
        .times(1)
        .returning(move |call_id, args| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            assert!(args.team_share.is_none());
            assert_eq!(args.live_share_with_team, Some(expected_toggle));
            // The team level never reaches the canonical writer for a live call.
            assert_eq!(
                args.share_permission
                    .as_ref()
                    .and_then(|p| p.team_share_access_level),
                None
            );
            Box::pin(async { Ok(()) })
        });
    // The realtime `call_share_with_team_toggled` message fans out to the
    // active participants.
    repo.expect_get_participants()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    repo
}

#[tokio::test]
async fn live_call_team_share_sets_pending_toggle_for_any_editor() {
    // A channel member (not the creator) may flip the toggle while the call
    // is live, through the explicit level or the legacy alias.
    for (request, expected) in [
        (
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
            true,
        ),
        (team_edit(Some(team_share_request(None)), None), false),
        (team_edit(None, Some(true)), true),
        (team_edit(None, Some(false)), false),
    ] {
        let repo = mock_live_edit_repo(expected);
        let event_broker = RecordingEventBroker::default();
        let service = build_mutation_service(repo, event_broker.clone());

        service
            .edit_call_record(authenticated_mutation_receipt(), request)
            .await
            .expect("live toggle succeeds");

        assert_updated_event(
            &event_broker,
            Some(MUTATED_EVENT_ACTOR),
            None,
            Some(expected),
        );
    }
}

#[tokio::test]
async fn live_call_team_share_rejects_non_view_levels_and_contradictions() {
    for request in [
        team_edit(Some(team_share_request(Some(AccessLevel::Edit))), None),
        team_edit(Some(team_share_request(None)), Some(true)),
    ] {
        let mut repo = MockCallRepository::new();
        repo.expect_get_call_record_by_call_id()
            .times(1)
            .returning(|_| Box::pin(async { Ok(Some(live_record())) }));
        let event_broker = RecordingEventBroker::default();
        let service = build_mutation_service(repo, event_broker.clone());

        let error = service
            .edit_call_record(authenticated_mutation_receipt(), request)
            .await
            .unwrap_err();

        assert!(matches!(error, CallError::InvalidRequest(_)));
        assert!(event_broker.events().is_empty());
    }
}

#[tokio::test]
async fn toggle_share_with_team_publishes_updated_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(live_record())) }));
    repo.expect_toggle_share_with_team()
        .times(1)
        .returning(|call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async { Ok((true, Some(MUTATED_EVENT_CHANNEL_ID))) })
        });
    repo.expect_get_participants()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Vec::new()) }));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    let share_with_team = service
        .toggle_share_with_team(authenticated_mutation_receipt())
        .await
        .expect("share toggle succeeds");

    assert!(share_with_team);
    assert_updated_event(&event_broker, Some(MUTATED_EVENT_ACTOR), None, Some(true));
}

#[tokio::test]
async fn toggle_share_with_team_on_archived_call_conflicts_without_events() {
    let mut repo = MockCallRepository::new();
    expect_archived_record(&mut repo);
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    assert!(matches!(
        service
            .toggle_share_with_team(authenticated_mutation_receipt())
            .await,
        Err(CallError::Conflict(_))
    ));
    assert!(event_broker.events().is_empty());
}

type StopRecordingCallService = CallServiceImpl<
    MockCallRepository,
    MockRtcClient,
    RecordingConnectionService,
    NoOpEntityAccessService,
    StubNotificationIngress,
    StubRecordingStorage,
    NoopCallSummarizer,
>;

fn build_stop_recording_service(
    repo: MockCallRepository,
    rtc_client: MockRtcClient,
    connections: RecordingConnectionService,
) -> StopRecordingCallService {
    CallServiceImpl::new(
        repo,
        rtc_client,
        connections,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    )
}

fn stop_requested_at() -> DateTime<Utc> {
    DateTime::from_timestamp(1_800_000_000, 0).unwrap()
}

fn expect_stop_call_recording(repo: &mut MockCallRepository, newly_stopped: bool) {
    repo.expect_stop_call_recording()
        .times(1)
        .returning(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move {
                Ok(StoppedCallRecording {
                    channel_id: Some(MUTATED_EVENT_CHANNEL_ID),
                    room_name: "room-1".to_string(),
                    egress_id: Some("egress-1".to_string()),
                    requested_at: stop_requested_at(),
                    newly_stopped,
                })
            })
        });
}

/// Confirms the stop it read, once the recorder and transcriber have stopped.
fn expect_confirm_call_recording_stop(
    repo: &mut MockCallRepository,
    rtc_client: &MockRtcClient,
    confirmed: bool,
) {
    let stopped_egress = rtc_client.stopped_egress.clone();
    let stopped_transcription = rtc_client.stopped_transcription.clone();
    repo.expect_confirm_call_recording_stop()
        .times(1)
        .returning(move |call_id, requested_at| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            assert_eq!(requested_at, stop_requested_at());
            assert_eq!(*stopped_egress.lock().unwrap(), vec!["egress-1"]);
            assert_eq!(*stopped_transcription.lock().unwrap(), vec!["room-1"]);
            Box::pin(async move { Ok(confirmed) })
        });
}

fn expect_one_participant(repo: &mut MockCallRepository) {
    repo.expect_get_participants()
        .times(1)
        .returning(|call_id| {
            let participant = CallParticipant {
                call_id: *call_id,
                user_id: user("member@example.com").as_ref().to_string(),
                joined_at: started_event_timestamp(),
            };
            Box::pin(async move { Ok(vec![participant]) })
        });
}

#[tokio::test]
async fn stop_call_recording_stops_the_recorder_and_transcriber_and_tells_participants() {
    let mut repo = MockCallRepository::new();
    expect_stop_call_recording(&mut repo, true);
    expect_one_participant(&mut repo);
    let rtc_client = MockRtcClient::new();
    expect_confirm_call_recording_stop(&mut repo, &rtc_client, true);
    let stopped_egress = rtc_client.stopped_egress.clone();
    let stopped_transcription = rtc_client.stopped_transcription.clone();
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    service
        .stop_call_recording(authenticated_mutation_receipt())
        .await
        .expect("stopping the recording succeeds");

    assert_eq!(
        *stopped_egress.lock().unwrap(),
        vec!["egress-1".to_string()]
    );
    assert_eq!(
        *stopped_transcription.lock().unwrap(),
        vec!["room-1".to_string()]
    );
    let messages = connections.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one participant event")
    };
    assert_eq!(message.message_type, "call_recording_stopped");
    assert_eq!(
        message.users,
        vec![user("member@example.com").as_ref().to_string()]
    );
    assert_eq!(
        message.message,
        json!({
            "call_id": MUTATED_EVENT_CALL_ID,
            "channel_id": MUTATED_EVENT_CHANNEL_ID,
            "stopped_by": user("editor@example.com").as_ref(),
        })
    );
}

/// An earlier request may have stamped the call and then failed to stop the
/// recorder; stopping again must finish the job.
#[tokio::test]
async fn stopping_a_stopped_recording_stops_the_recorder_and_transcriber_again() {
    let mut repo = MockCallRepository::new();
    expect_stop_call_recording(&mut repo, false);
    expect_one_participant(&mut repo);
    let rtc_client = MockRtcClient::new();
    expect_confirm_call_recording_stop(&mut repo, &rtc_client, true);
    let stopped_egress = rtc_client.stopped_egress.clone();
    let stopped_transcription = rtc_client.stopped_transcription.clone();
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    service
        .stop_call_recording(authenticated_mutation_receipt())
        .await
        .expect("stopping again succeeds");

    assert_eq!(
        *stopped_egress.lock().unwrap(),
        vec!["egress-1".to_string()]
    );
    assert_eq!(
        *stopped_transcription.lock().unwrap(),
        vec!["room-1".to_string()]
    );
    assert_eq!(connections.messages().len(), 1);
}

/// The stop stays unconfirmed, so clients keep offering it and the sweeper
/// retries it.
#[tokio::test]
async fn a_recorder_that_will_not_stop_fails_the_request_without_telling_participants() {
    let mut repo = MockCallRepository::new();
    expect_stop_call_recording(&mut repo, true);
    repo.expect_confirm_call_recording_stop().never();
    let mut rtc_client = MockRtcClient::new();
    let unavailable = UpstreamError {
        service: "Call recording",
        failure: UpstreamFailure::Unavailable,
    };
    rtc_client.egress_stop_failure = Some(unavailable);
    let stopped_transcription = rtc_client.stopped_transcription.clone();
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    let result = service
        .stop_call_recording(authenticated_mutation_receipt())
        .await;

    assert!(matches!(result, Err(CallError::Upstream(error)) if error == unavailable));
    // The transcriber still leaves, so less keeps running until the retry.
    assert_eq!(
        *stopped_transcription.lock().unwrap(),
        vec!["room-1".to_string()]
    );
    assert!(connections.messages().is_empty());
}

/// A recorder or transcriber that started as the recording stopped, and would
/// not stop, asked for the stop again: this stop cannot confirm it.
#[tokio::test]
async fn a_stop_requested_again_meanwhile_fails_without_telling_participants() {
    let mut repo = MockCallRepository::new();
    expect_stop_call_recording(&mut repo, true);
    let rtc_client = MockRtcClient::new();
    expect_confirm_call_recording_stop(&mut repo, &rtc_client, false);
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    let result = service
        .stop_call_recording(authenticated_mutation_receipt())
        .await;

    assert!(matches!(
        result,
        Err(CallError::Upstream(UpstreamError {
            service: "Call recording",
            failure: UpstreamFailure::Unavailable,
        }))
    ));
    assert!(connections.messages().is_empty());
}

#[tokio::test]
async fn the_sweeper_stops_unconfirmed_recordings_again() {
    let mut repo = MockCallRepository::new();
    repo.expect_list_active_calls()
        .times(1)
        .returning(|| Box::pin(async { Ok(Vec::new()) }));
    repo.expect_list_unconfirmed_recording_stops()
        .times(1)
        .returning(|| Box::pin(async { Ok(vec![MUTATED_EVENT_CALL_ID]) }));
    expect_stop_call_recording(&mut repo, false);
    expect_one_participant(&mut repo);
    let rtc_client = MockRtcClient::new();
    expect_confirm_call_recording_stop(&mut repo, &rtc_client, true);
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    service
        .reconcile_stale_calls()
        .await
        .expect("reconciliation succeeds");

    let messages = connections.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one participant event")
    };
    assert_eq!(message.message_type, "call_recording_stopped");
    assert_eq!(
        message.message,
        json!({
            "call_id": MUTATED_EVENT_CALL_ID,
            "channel_id": MUTATED_EVENT_CHANNEL_ID,
            "stopped_by": null,
        })
    );
}

#[tokio::test]
async fn a_failed_retry_does_not_fail_the_sweep() {
    let mut repo = MockCallRepository::new();
    repo.expect_list_active_calls()
        .times(1)
        .returning(|| Box::pin(async { Ok(Vec::new()) }));
    repo.expect_list_unconfirmed_recording_stops()
        .times(1)
        .returning(|| Box::pin(async { Ok(vec![MUTATED_EVENT_CALL_ID]) }));
    expect_stop_call_recording(&mut repo, false);
    repo.expect_confirm_call_recording_stop().never();
    let mut rtc_client = MockRtcClient::new();
    rtc_client.egress_stop_failure = Some(UpstreamError {
        service: "Call recording",
        failure: UpstreamFailure::Unavailable,
    });
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    service
        .reconcile_stale_calls()
        .await
        .expect("a failed retry is left for the next sweep");
    assert!(connections.messages().is_empty());
}

/// A stop that never answers is given up on, so the other calls' stops still
/// run this round.
#[tokio::test(start_paused = true)]
async fn a_hung_retry_does_not_hold_up_the_sweep() {
    let hung_call = Uuid::now_v7();
    let mut repo = MockCallRepository::new();
    repo.expect_list_active_calls()
        .times(1)
        .returning(|| Box::pin(async { Ok(Vec::new()) }));
    repo.expect_list_unconfirmed_recording_stops()
        .times(1)
        .returning(move || Box::pin(async move { Ok(vec![hung_call, MUTATED_EVENT_CALL_ID]) }));
    repo.expect_stop_call_recording()
        .times(2)
        .returning(move |call_id| {
            let hung = *call_id == hung_call;
            Box::pin(async move {
                Ok(StoppedCallRecording {
                    channel_id: Some(MUTATED_EVENT_CHANNEL_ID),
                    room_name: if hung { "room-hung" } else { "room-1" }.to_string(),
                    egress_id: Some(if hung { "egress-hung" } else { "egress-1" }.to_string()),
                    requested_at: stop_requested_at(),
                    newly_stopped: false,
                })
            })
        });
    repo.expect_confirm_call_recording_stop()
        .withf(|call_id, _| *call_id == MUTATED_EVENT_CALL_ID)
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(true) }));
    expect_one_participant(&mut repo);
    let mut rtc_client = MockRtcClient::new();
    rtc_client.hung_egress = Some("egress-hung");
    let stopped_egress = rtc_client.stopped_egress.clone();
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    service
        .reconcile_stale_calls()
        .await
        .expect("a hung retry is left for the next sweep");

    assert_eq!(*stopped_egress.lock().unwrap(), vec!["egress-1"]);
    let messages = connections.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one participant event")
    };
    assert_eq!(message.message["call_id"], json!(MUTATED_EVENT_CALL_ID));
}

#[tokio::test]
async fn stopping_an_archived_calls_recording_conflicts() {
    let mut repo = MockCallRepository::new();
    repo.expect_stop_call_recording()
        .times(1)
        .returning(|_| Box::pin(async { Err(CallError::Conflict("archived".to_string())) }));
    let rtc_client = MockRtcClient::new();
    let stopped_egress = rtc_client.stopped_egress.clone();
    let stopped_transcription = rtc_client.stopped_transcription.clone();
    let connections = RecordingConnectionService::default();
    let service = build_stop_recording_service(repo, rtc_client, connections.clone());

    assert!(matches!(
        service
            .stop_call_recording(authenticated_mutation_receipt())
            .await,
        Err(CallError::Conflict(_))
    ));
    assert!(stopped_egress.lock().unwrap().is_empty());
    assert!(stopped_transcription.lock().unwrap().is_empty());
    assert!(connections.messages().is_empty());
}

fn transcript_segment(segment_id: &str, started_at: DateTime<Utc>) -> TranscriptSegmentRequest {
    TranscriptSegmentRequest {
        segment_id: segment_id.to_string(),
        speaker_id: user("member@example.com").as_ref().to_string(),
        diarized_speaker_id: None,
        content: "hello".to_string(),
        started_at,
        ended_at: None,
        is_final: true,
        stream_started_at: None,
        embedding: None,
    }
}

/// Segment times come from the transcriber's clock, and a segment that started
/// before the stop may run past it, so none is kept once the call is stamped.
#[tokio::test]
async fn a_stopped_recording_takes_no_more_transcript() {
    let stopped_at = started_event_timestamp();
    let mut repo = MockCallRepository::new();
    let mut stopped = false;
    repo.expect_get_call_by_room_name()
        .times(3)
        .returning(move |_| {
            let mut call = active_call(MUTATED_EVENT_CALL_ID);
            call.recording_stopped_at = stopped.then_some(stopped_at);
            stopped = true;
            Box::pin(async move { Ok(Some(call)) })
        });
    repo.expect_create_transcript_segment()
        .times(1)
        .withf(|_, segment, _| segment.segment_id == "before")
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    let service = build_stop_recording_service(
        repo,
        MockRtcClient::new(),
        RecordingConnectionService::default(),
    );

    let earlier = stopped_at - chrono::Duration::seconds(5);
    service
        .ingest_transcript_segment(
            &MUTATED_EVENT_CALL_ID,
            transcript_segment("before", earlier),
        )
        .await
        .expect("a segment that arrives before the stop is kept");
    service
        .ingest_transcript_segment(&MUTATED_EVENT_CALL_ID, transcript_segment("late", earlier))
        .await
        .expect("a segment that started earlier but arrives after the stop is dropped");
    service
        .ingest_transcript_segment(
            &MUTATED_EVENT_CALL_ID,
            transcript_segment("after", stopped_at),
        )
        .await
        .expect("a segment from after the stop is dropped without error");
}

/// Standalone records retain individual access, but cannot enter team memory.
fn standalone_record(is_active: bool) -> CallRecord {
    let mut record = call_record_for_mutation();
    record.channel_id = None;
    record.is_active = is_active;
    record
}

#[tokio::test]
async fn standalone_call_team_memory_enable_is_forbidden_live_and_archived() {
    for is_active in [true, false] {
        for request in [
            team_edit(Some(team_share_request(Some(AccessLevel::View))), None),
            team_edit(None, Some(true)),
        ] {
            let mut repo = MockCallRepository::new();
            repo.expect_get_call_record_by_call_id()
                .times(1)
                .returning(move |_| {
                    Box::pin(async move { Ok(Some(standalone_record(is_active))) })
                });
            let events = RecordingEventBroker::default();
            let service = build_mutation_service(repo, events.clone());

            assert!(matches!(
                service
                    .edit_call_record(creator_mutation_receipt(), request)
                    .await,
                Err(CallError::Forbidden(_))
            ));
            assert!(events.events().is_empty());
        }
    }
}

#[tokio::test]
async fn standalone_call_team_memory_enable_is_forbidden_through_generic_share_policy() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(2)
        .returning(|_| Box::pin(async { Ok(Some(standalone_record(false))) }));
    let events = RecordingEventBroker::default();
    let service = build_mutation_service(repo, events.clone());

    assert!(matches!(
        service
            .update_share_policy(
                EntityType::Call.with_entity_string(MUTATED_EVENT_CALL_ID.to_string()),
                creator_mutation_receipt(),
                team_share_request(Some(AccessLevel::View)),
            )
            .await,
        Err(entity_mutation::EntityMutationErrorCode::Forbidden(_))
    ));
    assert!(events.events().is_empty());
}

#[tokio::test]
async fn standalone_call_team_memory_can_be_explicitly_cleared_live_and_archived() {
    for is_active in [true, false] {
        for request in [
            team_edit(Some(team_share_request(None)), None),
            team_edit(None, Some(false)),
        ] {
            let repo = if is_active {
                let mut repo = MockCallRepository::new();
                repo.expect_get_call_record_by_call_id()
                    .times(1)
                    .returning(|_| Box::pin(async { Ok(Some(standalone_record(true))) }));
                repo.expect_patch_call_record()
                    .times(1)
                    .returning(|_, args| {
                        assert_eq!(args.live_share_with_team, Some(false));
                        assert!(args.team_share.is_none());
                        Box::pin(async { Ok(()) })
                    });
                repo.expect_get_participants()
                    .times(1)
                    .returning(|_| Box::pin(async { Ok(Vec::new()) }));
                repo
            } else {
                let mut facts = team_share_facts();
                facts.current = Some(TeamShareGrant {
                    team_id: CREATOR_TEAM_ID,
                    level: TeamShareLevel::View,
                });
                mock_team_share_repo(facts, standalone_record(false), None)
            };
            let events = RecordingEventBroker::default();
            let service = build_mutation_service(repo, events.clone());

            service
                .edit_call_record(creator_mutation_receipt(), request)
                .await
                .unwrap();
            let published = events.events();
            assert_eq!(published.len(), 1);
            assert_eq!(published[0].envelope["metadata"]["share_with_team"], false);
            assert!(published[0].envelope["metadata"]["channel_id"].is_null());
        }
    }
}

#[tokio::test]
async fn standalone_team_memory_toggle_cannot_enable_but_can_clear_old_intent() {
    for old_intent in [true, false] {
        let mut repo = MockCallRepository::new();
        repo.expect_get_call_record_by_call_id()
            .times(1)
            .returning(move |_| {
                let mut record = standalone_record(true);
                record.share_with_team = old_intent;
                Box::pin(async move { Ok(Some(record)) })
            });
        if old_intent {
            repo.expect_patch_call_record()
                .times(1)
                .returning(|_, args| {
                    assert_eq!(args.live_share_with_team, Some(false));
                    assert!(args.team_share.is_none());
                    Box::pin(async { Ok(()) })
                });
            repo.expect_get_participants()
                .times(1)
                .returning(|_| Box::pin(async { Ok(Vec::new()) }));
        }
        let events = RecordingEventBroker::default();
        let service = build_mutation_service(repo, events.clone());
        let result = service
            .toggle_share_with_team(creator_mutation_receipt())
            .await;
        if old_intent {
            assert!(!result.unwrap());
            assert_eq!(events.events().len(), 1);
        } else {
            assert!(matches!(result, Err(CallError::Forbidden(_))));
            assert!(events.events().is_empty());
        }
    }
}

#[tokio::test]
async fn graphql_team_sharing_still_rejects_active_calls() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .returning(|_| {
            let mut record = call_record_for_mutation();
            record.is_active = true;
            Box::pin(async move { Ok(Some(record)) })
        });
    repo.expect_resolve_channel_name()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(None) }));
    // Loading an active call record resolves the viewer's decline state.
    repo.expect_has_declined()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(false) }));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    let error = service
        .update_share_policy(
            EntityType::Call.with_entity_string(MUTATED_EVENT_CALL_ID.to_string()),
            creator_mutation_receipt(),
            team_share_request(Some(AccessLevel::View)),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        error,
        entity_mutation::EntityMutationErrorCode::Conflict(_)
    ));
    assert!(event_broker.events().is_empty());
}

fn mock_delete_repo(
    record: Option<CallRecord>,
    delete_result: anyhow::Result<Option<DeletedCallRecordStorageKeys>>,
) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { Ok(record) })
        });
    repo.expect_delete_call_record()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { delete_result })
        });
    repo
}

#[tokio::test]
async fn delete_call_record_publishes_deleted_event() {
    let repo = mock_delete_repo(
        Some(call_record_for_mutation()),
        Ok(Some(DeletedCallRecordStorageKeys::default())),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .delete_call_record(authenticated_mutation_receipt())
        .await
        .expect("deletion succeeds");

    assert_deleted_event(&event_broker);
}

#[tokio::test]
async fn no_op_delete_call_record_does_not_publish_deleted_event() {
    let repo = mock_delete_repo(None, Ok(None));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    service
        .delete_call_record(authenticated_mutation_receipt())
        .await
        .expect("unknown record deletion remains idempotent");

    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn failed_delete_call_record_does_not_publish_deleted_event() {
    let repo = mock_delete_repo(
        Some(call_record_for_mutation()),
        Err(anyhow::anyhow!("delete failed")),
    );
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());

    assert!(
        service
            .delete_call_record(authenticated_mutation_receipt())
            .await
            .is_err()
    );
    assert!(event_broker.events().is_empty());
}

#[tokio::test]
async fn delete_entity_permanently_publishes_one_deleted_event() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(2)
        .returning(|call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async { Ok(Some(call_record_for_mutation())) })
        });
    repo.expect_resolve_channel_name()
        .times(1)
        .returning(|channel_id, user_id| {
            assert_eq!(*channel_id, MUTATED_EVENT_CHANNEL_ID);
            assert_eq!(user_id.as_ref(), MUTATED_EVENT_ACTOR);
            Box::pin(async { Ok(None) })
        });
    repo.expect_delete_call_record()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(DeletedCallRecordStorageKeys::default())) }));
    let event_broker = RecordingEventBroker::default();
    let service = build_mutation_service(repo, event_broker.clone());
    let entity =
        model_entity::EntityType::Call.with_entity_string(MUTATED_EVENT_CALL_ID.to_string());

    service
        .delete_entity_permanently(entity, authenticated_mutation_receipt())
        .await
        .expect("entity mutation deletion succeeds");

    assert_deleted_event(&event_broker);
}

const SUMMARIZED_EVENT_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b700);
const SUMMARIZED_EVENT_CHANNEL_ID: Uuid = Uuid::from_u128(0x6f6f8b0a_6f9f_4a3f_9c3a_2b1e5d4c7a93);
const SUMMARIZED_EVENT_SUMMARY: &str = "Private generated summary text";
const SUMMARIZED_EVENT_NAME: &str = "Private generated call name";

#[derive(Clone, Copy)]
enum GeneratedNameResult {
    Generated,
    NoName,
    Failed,
}

#[derive(Clone)]
struct StubCallSummarizer {
    summary: Option<&'static str>,
    generated_name: GeneratedNameResult,
    summary_calls: Arc<AtomicUsize>,
    name_calls: Arc<AtomicUsize>,
}

impl StubCallSummarizer {
    fn new(summary: Option<&'static str>, generated_name: GeneratedNameResult) -> Self {
        Self {
            summary,
            generated_name,
            summary_calls: Arc::new(AtomicUsize::new(0)),
            name_calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn name_calls(&self) -> usize {
        self.name_calls.load(Ordering::SeqCst)
    }
}

impl CallSummarizer for StubCallSummarizer {
    type Err = anyhow::Error;

    async fn summarize_call(
        &self,
        call_id: &Uuid,
        transcript: Vec<CallRecordTranscriptSegment>,
    ) -> Result<Option<String>, Self::Err> {
        assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
        assert_eq!(transcript.len(), 1);
        self.summary_calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.summary.map(str::to_string))
    }

    async fn generate_call_name(
        &self,
        call_id: &Uuid,
        summary: &str,
    ) -> Result<Option<String>, Self::Err> {
        assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
        assert_eq!(summary, SUMMARIZED_EVENT_SUMMARY);
        self.name_calls.fetch_add(1, Ordering::SeqCst);

        match self.generated_name {
            GeneratedNameResult::Generated => Ok(Some(SUMMARIZED_EVENT_NAME.to_string())),
            GeneratedNameResult::NoName => Ok(None),
            GeneratedNameResult::Failed => Err(anyhow::anyhow!("call naming failed")),
        }
    }

    async fn generate_custom_speakers(
        &self,
        _transcript: Vec<crate::domain::models::EnrichedCallTranscript>,
        _candidate_speakers: Vec<MacroUserIdStr<'static>>,
    ) -> Result<Vec<crate::domain::models::CallTranscriptCustomSpeakerResult>, Self::Err> {
        Ok(Vec::new())
    }
}

#[derive(Clone, Copy)]
enum NamePersistence {
    NotAttempted,
    Persisted(bool),
    Failed,
}

fn summarized_call_record(custom_name: Option<&str>) -> CallRecord {
    CallRecord {
        discussion: crate::domain::models::CallDiscussion::CallChat {
            call_id: Uuid::nil(),
        },
        call_id: SUMMARIZED_EVENT_CALL_ID,
        channel_id: Some(SUMMARIZED_EVENT_CHANNEL_ID),
        room_name: Some(SUMMARIZED_EVENT_CHANNEL_ID.to_string()),
        created_by: "macro|creator@example.com".to_string(),
        started_at: started_event_timestamp(),
        ended_at: Some(started_event_timestamp()),
        duration_ms: Some(10_000),
        egress_id: None,
        recording_started_at: None,
        recording_key: None,
        preview_key: None,
        recording_url: None,
        recording_preview_url: None,
        channel_name: None,
        custom_name: custom_name.map(str::to_string),
        summary: None,
        team_share_access_level: None,
        share_with_team: false,
        recording_stopped: false,
        is_active: false,
        status: None,
        user_access_level: None,
        viewer_has_declined: false,
        participants: Vec::new(),
        guests: Vec::new(),
        transcript: vec![CallRecordTranscriptSegment {
            transcript_id: Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b701),
            segment_id: Some("segment-1".to_string()),
            speaker_id: "macro|speaker@example.com".to_string(),
            diarized_speaker_id: Some("speaker-1".to_string()),
            content: "Discuss the event publication behavior.".to_string(),
            started_at: started_event_timestamp(),
            ended_at: Some(started_event_timestamp()),
            sequence_num: 1,
        }],
        source: None,
    }
}

fn mock_summarization_repo(
    custom_name: Option<&str>,
    summary_persisted: Option<bool>,
    name_persistence: NamePersistence,
) -> MockCallRepository {
    let mut repo = MockCallRepository::new();
    repo.expect_get_enhanced_call_record_transcripts()
        .times(1)
        .returning(|call_id| {
            assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
            Box::pin(async { Ok(Vec::new()) })
        });

    let record = summarized_call_record(custom_name);
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(record)) })
        });

    if let Some(summary_persisted) = summary_persisted {
        repo.expect_insert_call_summary()
            .times(1)
            .returning(move |call_id, summary| {
                assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
                assert_eq!(summary, SUMMARIZED_EVENT_SUMMARY);
                Box::pin(async move { Ok(summary_persisted) })
            });
    }

    match name_persistence {
        NamePersistence::NotAttempted => {}
        NamePersistence::Persisted(name_persisted) => {
            repo.expect_set_custom_name_if_null()
                .times(1)
                .returning(move |call_id, name| {
                    assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
                    assert_eq!(name, SUMMARIZED_EVENT_NAME);
                    Box::pin(async move { Ok(name_persisted) })
                });
        }
        NamePersistence::Failed => {
            repo.expect_set_custom_name_if_null()
                .times(1)
                .returning(|call_id, name| {
                    assert_eq!(*call_id, SUMMARIZED_EVENT_CALL_ID);
                    assert_eq!(name, SUMMARIZED_EVENT_NAME);
                    Box::pin(async { Err(anyhow::anyhow!("name persistence failed")) })
                });
        }
    }

    repo
}

type SummarizationCallService<B> = CallServiceImpl<
    MockCallRepository,
    MockRtcClient,
    StubConnectionService,
    NoOpEntityAccessService,
    StubNotificationIngress,
    StubRecordingStorage,
    StubCallSummarizer,
    (),
    NoOpVoiceRepository,
    B,
>;

fn build_summarization_service<B: MacroEventBroker>(
    repo: MockCallRepository,
    summarizer: StubCallSummarizer,
    event_broker: B,
) -> SummarizationCallService<B> {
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

    service.with_event_broker(event_broker)
}

async fn run_direct_summarization(
    custom_name: Option<&str>,
    summary: Option<&'static str>,
    summary_persisted: Option<bool>,
    generated_name: GeneratedNameResult,
    name_persistence: NamePersistence,
    event_broker: RecordingEventBroker,
) -> (RecordingEventBroker, StubCallSummarizer) {
    let repo = mock_summarization_repo(custom_name, summary_persisted, name_persistence);
    let summarizer = StubCallSummarizer::new(summary, generated_name);
    let observed_broker = event_broker.clone();
    let service = build_summarization_service(repo, summarizer.clone(), event_broker);

    service
        .summarize_call(&SUMMARIZED_EVENT_CALL_ID)
        .await
        .expect("summarization succeeds");

    (observed_broker, summarizer)
}

fn assert_summarized_event(event_broker: &RecordingEventBroker, ai_name_generated: bool) {
    let events = event_broker.events();
    let [published] = events.as_slice() else {
        panic!("expected exactly one summarized event")
    };
    assert_eq!(published.topic, "macro.calls");
    assert_eq!(published.key, SUMMARIZED_EVENT_CALL_ID.to_string());

    let event_id = published.envelope["event_id"]
        .as_str()
        .expect("event id is a string");
    Uuid::parse_str(event_id).expect("event id is a UUID");

    let mut envelope = published.envelope.clone();
    envelope
        .as_object_mut()
        .expect("event envelope is an object")
        .remove("event_id");
    assert_eq!(
        envelope,
        json!({
            "schema_version": 1,
            "event_type": "call.record_summarized",
            "metadata": {
                "call_id": SUMMARIZED_EVENT_CALL_ID,
                "channel_id": SUMMARIZED_EVENT_CHANNEL_ID,
                "ai_name_generated": ai_name_generated,
            },
        })
    );

    let serialized_event = published.envelope.to_string();
    assert!(!serialized_event.contains(SUMMARIZED_EVENT_SUMMARY));
    assert!(!serialized_event.contains(SUMMARIZED_EVENT_NAME));
}

async fn wait_for_spawned_work(mut is_complete: impl FnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(2), async {
        while !is_complete() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("spawned summarization completed before timeout");
}

#[tokio::test]
async fn summarize_call_publishes_record_summarized_event() {
    let (broker, _) = run_direct_summarization(
        None,
        Some(SUMMARIZED_EVENT_SUMMARY),
        Some(true),
        GeneratedNameResult::Generated,
        NamePersistence::Persisted(true),
        RecordingEventBroker::default(),
    )
    .await;
    assert_summarized_event(&broker, true);

    let (no_summary_broker, no_summary_summarizer) = run_direct_summarization(
        None,
        None,
        None,
        GeneratedNameResult::Generated,
        NamePersistence::NotAttempted,
        RecordingEventBroker::default(),
    )
    .await;
    assert!(no_summary_broker.events().is_empty());
    assert_eq!(no_summary_summarizer.name_calls(), 0);

    let (deleted_record_broker, _) = run_direct_summarization(
        None,
        Some(SUMMARIZED_EVENT_SUMMARY),
        Some(false),
        GeneratedNameResult::Generated,
        NamePersistence::Persisted(false),
        RecordingEventBroker::default(),
    )
    .await;
    assert!(deleted_record_broker.events().is_empty());

    let failing_broker = RecordingEventBroker::failing();
    let (observed_failing_broker, _) = run_direct_summarization(
        Some("User-provided name"),
        Some(SUMMARIZED_EVENT_SUMMARY),
        Some(true),
        GeneratedNameResult::Generated,
        NamePersistence::NotAttempted,
        failing_broker,
    )
    .await;
    assert_eq!(observed_failing_broker.attempts(), 2);
    assert!(observed_failing_broker.events().is_empty());
}

#[tokio::test]
async fn spawned_summarization_publishes_record_summarized_event() {
    let event_broker = RecordingEventBroker::default();
    let summarizer = StubCallSummarizer::new(
        Some(SUMMARIZED_EVENT_SUMMARY),
        GeneratedNameResult::Generated,
    );
    let service =
        build_summarization_service(MockCallRepository::new(), summarizer, event_broker.clone());
    configure_repository_clone(
        &service.repo,
        mock_summarization_repo(None, Some(true), NamePersistence::Persisted(true)),
    );

    service.spawn_summarize_call(SUMMARIZED_EVENT_CALL_ID);
    wait_for_spawned_work(|| !event_broker.events().is_empty()).await;
    assert_summarized_event(&event_broker, true);

    let failing_broker = RecordingEventBroker::failing();
    let summarizer = StubCallSummarizer::new(
        Some(SUMMARIZED_EVENT_SUMMARY),
        GeneratedNameResult::Generated,
    );
    let service = build_summarization_service(
        MockCallRepository::new(),
        summarizer,
        failing_broker.clone(),
    );
    configure_repository_clone(
        &service.repo,
        mock_summarization_repo(None, Some(true), NamePersistence::Persisted(true)),
    );

    service.spawn_summarize_call(SUMMARIZED_EVENT_CALL_ID);
    wait_for_spawned_work(|| failing_broker.attempts() == 2).await;
    assert!(failing_broker.events().is_empty());
}

#[tokio::test]
async fn summarized_event_reports_ai_name_persistence() {
    let cases = [
        (
            None,
            GeneratedNameResult::Generated,
            NamePersistence::Persisted(true),
            true,
            1,
        ),
        (
            Some("User-provided name"),
            GeneratedNameResult::Generated,
            NamePersistence::NotAttempted,
            false,
            0,
        ),
        (
            None,
            GeneratedNameResult::NoName,
            NamePersistence::NotAttempted,
            false,
            1,
        ),
        (
            None,
            GeneratedNameResult::Failed,
            NamePersistence::NotAttempted,
            false,
            1,
        ),
        (
            None,
            GeneratedNameResult::Generated,
            NamePersistence::Persisted(false),
            false,
            1,
        ),
        (
            None,
            GeneratedNameResult::Generated,
            NamePersistence::Failed,
            false,
            1,
        ),
    ];

    for (custom_name, generated_name, name_persistence, expected_ai_name, expected_name_calls) in
        cases
    {
        let (broker, summarizer) = run_direct_summarization(
            custom_name,
            Some(SUMMARIZED_EVENT_SUMMARY),
            Some(true),
            generated_name,
            name_persistence,
            RecordingEventBroker::default(),
        )
        .await;

        assert_summarized_event(&broker, expected_ai_name);
        assert_eq!(summarizer.name_calls(), expected_name_calls);
    }
}

#[cfg(feature = "outbound")]
const CALL1: Uuid = Uuid::from_u128(0x00000000_0000_0000_0000_0000000ca110);
#[cfg(feature = "outbound")]
const MACRO_USER_A: Uuid = Uuid::from_u128(0xaaaaaaaa_aaaa_aaaa_aaaa_aaaaaaaaaaa1);
#[cfg(feature = "outbound")]
const MACRO_USER_B: Uuid = Uuid::from_u128(0xbbbbbbbb_bbbb_bbbb_bbbb_bbbbbbbbbbb2);

#[cfg(feature = "outbound")]
fn axis_unit_vector(axis: usize) -> Vec<f32> {
    let mut v = vec![0.0_f32; 256];
    v[axis] = 1.0;
    v
}

#[cfg(feature = "outbound")]
async fn insert_voice(
    pool: &sqlx::Pool<sqlx::Postgres>,
    voice_id: Uuid,
    axis: usize,
) -> anyhow::Result<()> {
    sqlx::query("INSERT INTO voice (id, embedding) VALUES ($1, $2)")
        .bind(voice_id)
        .bind(pgvector::Vector::from(axis_unit_vector(axis)))
        .execute(pool)
        .await?;
    Ok(())
}

#[cfg(feature = "outbound")]
async fn insert_user_mapping(
    pool: &sqlx::Pool<sqlx::Postgres>,
    user_id: &MacroUserIdStr<'_>,
    macro_user_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(macro_user_id)
    .bind(user_id.as_ref())
    .bind(user_id.email_str())
    .bind(format!("cus_{macro_user_id}"))
    .execute(pool)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO "User" (id, email, "stripeCustomerId", macro_user_id)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (id) DO UPDATE SET macro_user_id = EXCLUDED.macro_user_id
        "#,
    )
    .bind(user_id.as_ref())
    .bind(user_id.email_str())
    .bind(format!("cus_{macro_user_id}"))
    .bind(macro_user_id)
    .execute(pool)
    .await?;

    Ok(())
}

#[test]
fn extract_key_from_full_s3_url() {
    let url = "https://macro-call-recording-prod.s3.amazonaws.com/calls/0195cea6-fc16-72f2-93b6-144df711f270/2026-04-10T210832.mp4";
    assert_eq!(
        extract_recording_key(url),
        "0195cea6-fc16-72f2-93b6-144df711f270/2026-04-10T210832.mp4"
    );
}

#[test]
fn extract_key_fallback_when_no_calls_prefix() {
    let url = "s3://bucket/some/other/path.mp4";
    assert_eq!(extract_recording_key(url), url);
}

#[test]
fn extract_key_from_bare_calls_path() {
    let url = "calls/abc-123/recording.mp4";
    assert_eq!(extract_recording_key(url), "abc-123/recording.mp4");
}

#[test]
fn derive_preview_key_from_recording_key_uses_recording_stem_path() {
    assert_eq!(
        derive_preview_key_from_recording_key("abc-123/recording.mp4").as_deref(),
        Some("calls/abc-123/recording/PREVIEW.jpg")
    );
}

#[test]
fn derive_preview_key_from_recording_key_accepts_prefixed_recording_key() {
    assert_eq!(
        derive_preview_key_from_recording_key("calls/abc-123/recording.mp4").as_deref(),
        Some("calls/abc-123/recording/PREVIEW.jpg")
    );
}

#[test]
fn derive_preview_key_from_recording_key_strips_only_trailing_mp4_suffix() {
    assert_eq!(
        derive_preview_key_from_recording_key("abc-123/recording.v1.mp4").as_deref(),
        Some("calls/abc-123/recording.v1/PREVIEW.jpg")
    );
}

#[test]
fn derive_preview_key_from_recording_key_returns_none_without_parent() {
    assert!(derive_preview_key_from_recording_key("recording.mp4").is_none());
}

#[test]
fn derive_preview_keys_from_recording_key_includes_new_and_legacy_mp4_paths() {
    assert_eq!(
        derive_preview_keys_from_recording_key("abc-123/recording.mp4"),
        vec![
            "calls/abc-123/recording/PREVIEW.jpg".to_string(),
            "calls/abc-123/recording.mp4/PREVIEW.jpg".to_string(),
        ]
    );
}

#[test]
fn group_recipients_by_channel_name_uses_each_recipients_own_view_of_a_dm() {
    // Jacob calls Teo in their DM. Teo sees the DM as "Jacob Beckerman"; the
    // caller's view ("Teo Nys") must never be what Teo is pushed.
    let teo = user("teo@example.com");
    let names = HashMap::from([(teo.clone().into_owned(), "Jacob Beckerman".to_string())]);

    let groups = group_recipients_by_channel_name([teo.clone()], &names);

    assert_eq!(
        groups,
        HashMap::from([(Some("Jacob Beckerman".to_string()), HashSet::from([teo]))])
    );
}

#[test]
fn group_recipients_by_channel_name_collapses_a_named_channel_into_one_group() {
    let alice = user("alice@example.com");
    let bob = user("bob@example.com");
    let names = HashMap::from([
        (alice.clone().into_owned(), "general".to_string()),
        (bob.clone().into_owned(), "general".to_string()),
    ]);

    let groups = group_recipients_by_channel_name([alice.clone(), bob.clone()], &names);

    assert_eq!(
        groups,
        HashMap::from([(Some("general".to_string()), HashSet::from([alice, bob]))])
    );
}

#[test]
fn group_recipients_by_channel_name_splits_unnamed_group_dm_per_viewer() {
    let alice = user("alice@example.com");
    let bob = user("bob@example.com");
    let names = HashMap::from([
        (alice.clone().into_owned(), "Bob, Carla".to_string()),
        (bob.clone().into_owned(), "Alice, Carla".to_string()),
    ]);

    let groups = group_recipients_by_channel_name([alice.clone(), bob.clone()], &names);

    assert_eq!(
        groups,
        HashMap::from([
            (Some("Bob, Carla".to_string()), HashSet::from([alice])),
            (Some("Alice, Carla".to_string()), HashSet::from([bob])),
        ])
    );
}

#[test]
fn group_recipients_by_channel_name_buckets_unresolved_recipients_under_none() {
    let alice = user("alice@example.com");
    let bob = user("bob@example.com");
    let names = HashMap::from([(alice.clone().into_owned(), "general".to_string())]);

    let groups = group_recipients_by_channel_name([alice.clone(), bob.clone()], &names);

    assert_eq!(
        groups,
        HashMap::from([
            (Some("general".to_string()), HashSet::from([alice])),
            (None, HashSet::from([bob])),
        ])
    );
}

#[test]
fn exclude_voip_recipients_keeps_users_without_voip_delivery() {
    let alice = user("alice@example.com");
    let bob = user("bob@example.com");
    let recipients = HashSet::from([alice.clone(), bob.clone()]);
    let voip_recipients = HashSet::from([alice]);

    let filtered = exclude_voip_recipients(recipients, &voip_recipients);

    assert_eq!(filtered, HashSet::from([bob]));
}

#[test]
fn exclude_voip_recipients_returns_empty_when_all_users_received_voip() {
    let alice = user("alice@example.com");
    let bob = user("bob@example.com");
    let recipients = HashSet::from([alice.clone(), bob.clone()]);
    let voip_recipients = HashSet::from([alice, bob]);

    let filtered = exclude_voip_recipients(recipients, &voip_recipients);

    assert!(filtered.is_empty());
}

#[tokio::test]
async fn build_voip_push_payloads_mints_a_distinct_token_per_recipient() {
    let alice = user("alice@example.com").into_owned();
    let bob = user("bob@example.com").into_owned();
    let mock = MockRtcClient::new();
    mock.set_token(alice.as_ref(), Ok("token-alice".to_string()));
    mock.set_token(bob.as_ref(), Ok("token-bob".to_string()));

    let recipients = vec![alice.clone(), bob.clone()];
    let payloads = mock
        .build_voip_push_payloads(VoipPushPayloadRequest {
            recipients: &recipients,
            room_name: "room-1",
            call_id: Uuid::nil(),
            channel_id: "channel-1",
            channel_name: "general",
            caller_name: "Carla",
            livekit_server_url: "wss://lk.example",
            ring_status_url: Some("https://api.example/call/ring-status/0"),
        })
        .await;

    assert_eq!(payloads.len(), 2);
    for (_, payload) in &payloads {
        assert_eq!(
            payload.ring_status_url.as_deref(),
            Some("https://api.example/call/ring-status/0"),
            "ring_status_url should propagate into every recipient's payload"
        );
    }
    let by_id: HashMap<String, String> = payloads
        .into_iter()
        .map(|(id, p)| {
            (
                id.as_ref().to_string(),
                p.livekit_token.expect("livekit_token populated on success"),
            )
        })
        .collect();
    assert_eq!(by_id.get(alice.as_ref()).unwrap(), "token-alice");
    assert_eq!(by_id.get(bob.as_ref()).unwrap(), "token-bob");
    assert_eq!(mock.calls().len(), 2);
    for (room, _) in mock.calls() {
        assert_eq!(room, "room-1");
    }
}

#[tokio::test]
async fn build_voip_push_payloads_drops_recipients_whose_token_mint_fails() {
    let alice = user("alice@example.com").into_owned();
    let bob = user("bob@example.com").into_owned();
    let mock = MockRtcClient::new();
    mock.set_token(alice.as_ref(), Ok("token-alice".to_string()));
    mock.set_token(bob.as_ref(), Err(anyhow::anyhow!("livekit unreachable")));

    let recipients = vec![alice.clone(), bob.clone()];
    let payloads = mock
        .build_voip_push_payloads(VoipPushPayloadRequest {
            recipients: &recipients,
            room_name: "room-1",
            call_id: Uuid::nil(),
            channel_id: "channel-1",
            channel_name: "general",
            caller_name: "Carla",
            livekit_server_url: "wss://lk.example",
            ring_status_url: None,
        })
        .await;

    assert_eq!(
        payloads.len(),
        1,
        "bob's failed token mint should not block alice's payload"
    );
    let (id, payload) = &payloads[0];
    assert_eq!(id.as_ref(), alice.as_ref());
    assert_eq!(payload.livekit_token.as_deref(), Some("token-alice"));
    assert_eq!(
        payload.ring_status_url, None,
        "payload omits ring_status_url when the service has no base URL configured"
    );
}

#[tokio::test]
async fn build_voip_push_payloads_returns_empty_for_no_recipients() {
    let mock = MockRtcClient::new();
    let recipients: Vec<MacroUserIdStr<'static>> = Vec::new();

    let payloads = mock
        .build_voip_push_payloads(VoipPushPayloadRequest {
            recipients: &recipients,
            room_name: "room-1",
            call_id: Uuid::nil(),
            channel_id: "channel-1",
            channel_name: "general",
            caller_name: "Carla",
            livekit_server_url: "wss://lk.example",
            ring_status_url: None,
        })
        .await;

    assert!(payloads.is_empty());
    assert!(mock.calls().is_empty());
}

fn active_call(call_id: Uuid) -> Call {
    Call {
        id: call_id,
        channel_id: Some(Uuid::nil()),
        room_name: Uuid::nil().to_string(),
        created_by: "macro|carla@example.com".to_string(),
        created_at: chrono::Utc::now(),
        egress_id: None,
        recording_stopped_at: None,
    }
}

#[test]
fn resolve_ring_status_reports_ended_when_no_active_call() {
    let call_id = Uuid::from_u128(1);
    assert_eq!(
        resolve_ring_status(None, &call_id, false, false),
        RingStatus::Ended
    );
}

#[test]
fn resolve_ring_status_reports_ended_when_a_newer_call_replaced_the_polled_one() {
    let polled = Uuid::from_u128(1);
    let newer = active_call(Uuid::from_u128(2));
    assert_eq!(
        resolve_ring_status(Some(&newer), &polled, true, true),
        RingStatus::Ended,
        "a different active call in the room means the polled ring is dead"
    );
}

#[test]
fn resolve_ring_status_reports_answered_when_user_is_a_participant() {
    let call_id = Uuid::from_u128(1);
    let call = active_call(call_id);
    assert_eq!(
        resolve_ring_status(Some(&call), &call_id, true, false),
        RingStatus::Answered
    );
}

#[test]
fn resolve_ring_status_reports_declined_when_user_declined_elsewhere() {
    let call_id = Uuid::from_u128(1);
    let call = active_call(call_id);
    assert_eq!(
        resolve_ring_status(Some(&call), &call_id, false, true),
        RingStatus::Declined
    );
}

#[test]
fn resolve_ring_status_prefers_answered_over_an_earlier_decline() {
    let call_id = Uuid::from_u128(1);
    let call = active_call(call_id);
    assert_eq!(
        resolve_ring_status(Some(&call), &call_id, true, true),
        RingStatus::Answered,
        "a user who declined on one device and then joined on another is in the call"
    );
}

#[test]
fn resolve_ring_status_reports_ringing_when_user_has_not_joined() {
    let call_id = Uuid::from_u128(1);
    let call = active_call(call_id);
    assert_eq!(
        resolve_ring_status(Some(&call), &call_id, false, false),
        RingStatus::Ringing
    );
}

const DECLINE_CALL_ID: Uuid = Uuid::from_u128(0x0198a1b2_c3d4_7e5f_8061_728394a5b6d0);
const DECLINE_CHANNEL_ID: Uuid = Uuid::from_u128(0x3f6f8b0a_6f9f_4a3f_9c3a_2b1e5d4c7a91);
const DECLINE_ROOM: &str = "decline-room";

fn declinable_call() -> Call {
    Call {
        id: DECLINE_CALL_ID,
        channel_id: Some(DECLINE_CHANNEL_ID),
        room_name: DECLINE_ROOM.to_string(),
        created_by: STARTED_EVENT_CREATOR.to_string(),
        created_at: started_event_timestamp(),
        egress_id: None,
        recording_stopped_at: None,
    }
}

fn expect_recorded_decline(repo: &mut MockCallRepository, expected_user: &'static str) {
    repo.expect_record_decline()
        .withf(move |call_id, user_id| {
            *call_id == DECLINE_CALL_ID && user_id.as_ref() == user(expected_user).as_ref()
        })
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(()) }));
}

fn build_ring_token_service(
    repo: MockCallRepository,
    rtc_client: MockCallRtcClient,
    connection_service: RecordingConnectionService,
) -> impl CallService {
    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo,
        rtc_client,
        connection_service,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service
}

fn ring_token_client(identity: &'static str, room: Option<&'static str>) -> MockCallRtcClient {
    let mut rtc_client = MockCallRtcClient::new();
    rtc_client
        .expect_verify_access_token()
        .times(1)
        .returning(move |_| {
            Ok(VerifiedRingToken {
                identity: user(identity).as_ref().to_string(),
                room: room.map(str::to_string),
            })
        });
    rtc_client
}

#[tokio::test]
async fn decline_call_records_decline_and_notifies_only_the_declining_user() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .withf(|call_id| *call_id == DECLINE_CALL_ID)
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(declinable_call())) }));
    expect_recorded_decline(&mut repo, "callee@example.com");
    let connection_service = RecordingConnectionService::default();
    let service = build_get_or_create_service(
        repo,
        connection_service.clone(),
        RecordingEventBroker::default(),
        false,
    );

    service
        .decline_call(&DECLINE_CALL_ID, user("callee@example.com"))
        .await
        .expect("declining an active call succeeds");

    let messages = connection_service.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one channel message")
    };
    assert_eq!(message.message_type, "call_declined");
    assert_eq!(
        message.users,
        vec![user("callee@example.com").as_ref().to_string()],
        "only the declining user's own devices are told to stop ringing"
    );
    assert_eq!(
        message.message,
        json!({
            "channel_id": DECLINE_CHANNEL_ID,
            "call_id": DECLINE_CALL_ID,
            "user_id": user("callee@example.com").as_ref(),
        })
    );
}

#[tokio::test]
async fn decline_call_without_an_active_call_is_not_found() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_id()
        .withf(|call_id| *call_id == DECLINE_CALL_ID)
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_record_decline().times(0);
    let connection_service = RecordingConnectionService::default();
    let service = build_get_or_create_service(
        repo,
        connection_service.clone(),
        RecordingEventBroker::default(),
        false,
    );

    let result = service
        .decline_call(&DECLINE_CALL_ID, user("callee@example.com"))
        .await;

    assert!(matches!(result, Err(CallError::NotFound(_))));
    assert!(connection_service.messages().is_empty());
}

#[tokio::test]
async fn decline_call_ignores_a_stale_call_id_after_the_channel_moved_on() {
    let mut repo = MockCallRepository::new();
    let stale_call_id = Uuid::from_u128(0xdead);
    repo.expect_get_call_by_id()
        .withf(move |call_id| *call_id == stale_call_id)
        .times(1)
        .returning(|_| Box::pin(async { Ok(None) }));
    repo.expect_record_decline().times(0);
    let connection_service = RecordingConnectionService::default();
    let service = build_get_or_create_service(
        repo,
        connection_service.clone(),
        RecordingEventBroker::default(),
        false,
    );

    let result = service
        .decline_call(&stale_call_id, user("callee@example.com"))
        .await;

    assert!(matches!(result, Err(CallError::NotFound(_))));
    assert!(connection_service.messages().is_empty());
}

#[tokio::test]
async fn decline_ring_declines_for_the_token_identity() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .withf(|room| room == DECLINE_ROOM)
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(declinable_call())) }));
    expect_recorded_decline(&mut repo, "callee@example.com");
    let connection_service = RecordingConnectionService::default();
    let service = build_ring_token_service(
        repo,
        ring_token_client("callee@example.com", Some(DECLINE_ROOM)),
        connection_service.clone(),
    );

    service
        .decline_ring(&DECLINE_CALL_ID, "voip-token")
        .await
        .expect("declining a ringing call succeeds");

    let messages = connection_service.messages();
    let [message] = messages.as_slice() else {
        panic!("expected exactly one channel message")
    };
    assert_eq!(message.message_type, "call_declined");
    assert_eq!(
        message.users,
        vec![user("callee@example.com").as_ref().to_string()]
    );
}

#[tokio::test]
async fn decline_ring_rejects_a_token_without_a_room_grant() {
    let mut repo = MockCallRepository::new();
    repo.expect_record_decline().times(0);
    let service = build_ring_token_service(
        repo,
        ring_token_client("callee@example.com", None),
        RecordingConnectionService::default(),
    );

    let result = service.decline_ring(&DECLINE_CALL_ID, "voip-token").await;

    assert!(matches!(result, Err(CallError::Auth)));
}

#[tokio::test]
async fn decline_ring_ignores_a_call_the_room_has_moved_on_from() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(declinable_call())) }));
    repo.expect_record_decline().times(0);
    let connection_service = RecordingConnectionService::default();
    let service = build_ring_token_service(
        repo,
        ring_token_client("callee@example.com", Some(DECLINE_ROOM)),
        connection_service.clone(),
    );

    let stale_call_id = Uuid::from_u128(0xdead);
    let result = service.decline_ring(&stale_call_id, "voip-token").await;

    assert!(matches!(result, Err(CallError::NotFound(_))));
    assert!(connection_service.messages().is_empty());
}

#[tokio::test]
async fn get_ring_status_reports_declined_for_the_token_identity() {
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .returning(|_| Box::pin(async { Ok(Some(declinable_call())) }));
    repo.expect_is_participant()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(false) }));
    repo.expect_has_declined()
        .withf(|call_id, user_id| {
            *call_id == DECLINE_CALL_ID && user_id == user("callee@example.com").as_ref()
        })
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(true) }));
    let service = build_ring_token_service(
        repo,
        ring_token_client("callee@example.com", Some(DECLINE_ROOM)),
        RecordingConnectionService::default(),
    );

    let response = service
        .get_ring_status(&DECLINE_CALL_ID, "voip-token")
        .await
        .expect("ring status resolves");

    assert_eq!(response.status, RingStatus::Declined);
}

#[cfg(feature = "outbound")]
#[sqlx::test(
    fixtures(path = "../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn enroll_stable_speaker_voices_links_all_voices_for_consistent_diarized_speakers(
    pool: sqlx::Pool<sqlx::Postgres>,
) -> anyhow::Result<()> {
    use crate::domain::models::TranscriptSegmentRequest;
    use crate::domain::ports::{CallRepository as _, VoiceRepository as _};
    use crate::outbound::{pg_call_repo::PgCallRepo, pg_voice_repo::PgVoiceRepo};
    use chrono::{Duration, Utc};

    let call_repo = PgCallRepo::new(pool.clone());
    let voice_repo = PgVoiceRepo::new(pool.clone());
    let user_a = MacroUserIdStr::parse_from_str("macro|user-a@test.com")?;
    let user_b = MacroUserIdStr::parse_from_str("macro|user-b@test.com")?;
    let voice_a = macro_uuid::generate_uuid_v7();
    let voice_b = macro_uuid::generate_uuid_v7();
    let now = Utc::now();

    insert_user_mapping(&pool, &user_a, MACRO_USER_A).await?;
    insert_user_mapping(&pool, &user_b, MACRO_USER_B).await?;
    insert_voice(&pool, voice_a, 0).await?;
    insert_voice(&pool, voice_b, 1).await?;

    let segments = [
        ("stable-a-1", user_a.as_ref(), Some("spk-a0"), voice_a),
        ("stable-a-2", user_a.as_ref(), Some("spk-a0"), voice_b),
        ("ambiguous-b-1", user_b.as_ref(), Some("spk-b0"), voice_a),
        ("ambiguous-b-2", user_b.as_ref(), Some("spk-b1"), voice_b),
    ];

    for (idx, (segment_id, speaker_id, diarized_speaker_id, voice_id)) in
        segments.into_iter().enumerate()
    {
        let started_at = now + Duration::seconds(idx as i64);
        call_repo
            .create_transcript_segment(
                &CALL1,
                &TranscriptSegmentRequest {
                    segment_id: segment_id.to_string(),
                    speaker_id: speaker_id.to_string(),
                    diarized_speaker_id: diarized_speaker_id.map(str::to_string),
                    content: segment_id.to_string(),
                    started_at,
                    ended_at: Some(started_at + Duration::milliseconds(100)),
                    is_final: true,
                    stream_started_at: None,
                    embedding: None,
                },
                Some(voice_id),
            )
            .await?;
    }

    let archived = call_repo.archive_call(&CALL1).await?;

    super::enroll_stable_speaker_voices_for_call_record(&call_repo, &voice_repo, archived.call_id)
        .await;

    let mut user_a_voices = voice_repo.get_user_voices(&MACRO_USER_A).await?;
    user_a_voices.sort();
    let mut expected = vec![voice_a, voice_b];
    expected.sort();
    assert_eq!(user_a_voices, expected);
    assert!(voice_repo.get_user_voices(&MACRO_USER_B).await?.is_empty());
    Ok(())
}

fn invitation_for_test() -> crate::domain::meetings::Meeting {
    crate::domain::meetings::Meeting {
        id: Uuid::now_v7(),
        share_token: crate::domain::meetings::MeetingToken::generate(),
        title: "Design review".to_string(),
        scheduled_start: None,
        scheduled_end: None,
        channel_id: None,
        channel_call_id: None,
        call_id: Some(ARCHIVED_EVENT_CALL_ID),
        user_id: user(ARCHIVED_EVENT_CREATOR).to_string(),
    }
}

#[derive(Clone)]
struct CallInviteIngress(Arc<AtomicUsize>);

impl NotificationIngress for CallInviteIngress {
    async fn send_notification<
        'a,
        T: notification::domain::models::Notification + Clone + 'static,
        U: serde::Serialize + Send + Sync + 'static,
    >(
        &'a self,
        request: notification::domain::models::request::SendNotificationRequest<'a, T, U>,
    ) -> Result<
        Option<notification::domain::models::NotificationResult<'a>>,
        rootcause::Report<notification::domain::service::SendNotificationError>,
    > {
        assert_eq!(T::TYPE_NAME, "call_invite");
        let request = serde_json::to_value(request).unwrap();
        assert!(
            !request["build_email"].is_null(),
            "an external recipient must get an email delivery"
        );
        assert_eq!(
            request["req"]["recipient_ids"],
            json!(["macro|guest@outside.example"])
        );
        let content = &request["req"]["notification"]["content"];
        assert_eq!(content["title"], "Design review");
        assert!(content["share_token"].as_str().unwrap().len() >= 20);
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    }
}

#[tokio::test]
async fn meeting_invites_authorize_owner_validate_email_and_queue_direct_email() {
    for (actor, email, permitted) in [
        ("other@example.com", "guest@outside.example", false),
        (ARCHIVED_EVENT_CREATOR, "invalid-email", false),
        (ARCHIVED_EVENT_CREATOR, " Guest@Outside.Example ", true),
    ] {
        let meeting = invitation_for_test();
        let token = meeting.share_token.clone();
        let mut repo = MockCallRepository::new();
        repo.expect_get_meeting()
            .times(1)
            .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
        let sent = Arc::new(AtomicUsize::new(0));
        let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
            repo,
            MockCallRtcClient::new(),
            StubConnectionService,
            NoOpEntityAccessService,
            CallInviteIngress(sent.clone()),
            StubRecordingStorage,
            "wss://livekit.example.com",
        );
        let result = service
            .invite_to_meeting(user(actor), token, email.to_string())
            .await;
        if permitted {
            assert!(result.is_ok());
        } else if actor == ARCHIVED_EVENT_CREATOR {
            assert!(matches!(result, Err(CallError::InvalidRequest(_))));
        } else {
            assert!(matches!(result, Err(CallError::Forbidden(_))));
        }
        assert_eq!(sent.load(Ordering::SeqCst), usize::from(permitted));
    }
}

#[tokio::test]
async fn meeting_cancellation_propagates_owner_authorization() {
    for allowed in [false, true] {
        let id = Uuid::now_v7();
        let mut repo = MockCallRepository::new();
        repo.expect_cancel_meeting()
            .times(1)
            .returning(move |meeting_id, actor| {
                assert_eq!(*meeting_id, id);
                assert_eq!(actor, user(ARCHIVED_EVENT_CREATOR).as_ref());
                Box::pin(async move { Ok(allowed) })
            });
        let service = build_webhook_service(
            repo,
            MockCallRtcClient::new(),
            RecordingEventBroker::default(),
        );
        let result = service
            .cancel_meeting(user(ARCHIVED_EVENT_CREATOR), &id)
            .await;
        if allowed {
            assert!(result.is_ok());
        } else {
            assert!(matches!(result, Err(CallError::Forbidden(_))));
        }
    }
}

#[tokio::test]
async fn guest_cannot_join_an_expired_channel_invitation() {
    let mut meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    meeting.channel_id = Some(ARCHIVED_EVENT_CHANNEL_ID);
    meeting.channel_call_id = Some(ARCHIVED_EVENT_CALL_ID);
    meeting.call_id = None;
    let mut repo = MockCallRepository::new();
    repo.expect_get_meeting()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
    let service = build_webhook_service(
        repo,
        MockCallRtcClient::new(),
        RecordingEventBroker::default(),
    );
    let result = service
        .join_meeting_guest(
            token,
            crate::domain::meetings::GuestJoinRequest {
                display_name: "Ada".to_string(),
            },
        )
        .await;
    assert!(matches!(result, Err(CallError::NotFound(_))));
}

#[tokio::test]
async fn guest_join_persists_the_guest_before_minting_a_room_scoped_token() {
    let mut meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    let mut active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    active.channel_id = None;
    meeting.call_id = Some(active.id);
    let room_name = active.room_name.clone();

    let mut seq = mockall::Sequence::new();
    let mut repo = MockCallRepository::new();
    repo.expect_get_meeting()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
    repo.expect_get_call_by_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
    repo.expect_add_guest()
        .times(1)
        .in_sequence(&mut seq)
        .returning(|call_id, _, name| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            // The request name arrives padded; validation must trim it.
            assert_eq!(name, "Ada Lovelace");
            Box::pin(async { Ok(()) })
        });
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_generate_guest_token()
        .times(1)
        .in_sequence(&mut seq)
        .returning(move |room, guest_id, name| {
            assert_eq!(room, ARCHIVED_EVENT_ROOM_NAME);
            assert_eq!(name, "Ada Lovelace");
            Box::pin(async move { Ok(format!("guest-token:{guest_id}")) })
        });
    let service = build_webhook_service(repo, rtc, RecordingEventBroker::default());

    let response = service
        .join_meeting_guest(
            token.clone(),
            crate::domain::meetings::GuestJoinRequest {
                display_name: "  Ada Lovelace  ".to_string(),
            },
        )
        .await
        .unwrap();
    assert_eq!(response.call_id, ARCHIVED_EVENT_CALL_ID);
    assert_eq!(response.room_name, room_name);
    assert_eq!(response.channel_id, None);
    assert_eq!(response.share_token, Some(token.into()));
    // The participant id is the opaque guest identity the token was minted for.
    let guest_id = GuestId::parse_rtc_identity(&response.participant_id).unwrap();
    assert_eq!(response.token, format!("guest-token:{guest_id}"));
}

#[tokio::test]
async fn guests_cannot_join_channel_linked_meetings() {
    let mut meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    meeting.channel_id = Some(ARCHIVED_EVENT_CHANNEL_ID);
    meeting.channel_call_id = Some(ARCHIVED_EVENT_CALL_ID);
    meeting.call_id = Some(ARCHIVED_EVENT_CALL_ID);
    let mut repo = MockCallRepository::new();
    repo.expect_get_meeting()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
    // No call lookup, no room creation, no guest row: the ban short-circuits.
    let service = build_webhook_service(
        repo,
        MockCallRtcClient::new(),
        RecordingEventBroker::default(),
    );
    let result = service
        .join_meeting_guest(
            token,
            crate::domain::meetings::GuestJoinRequest {
                display_name: "Ada".to_string(),
            },
        )
        .await;
    assert!(matches!(result, Err(CallError::Forbidden(_))));
}

#[tokio::test]
async fn email_invites_are_forbidden_for_channel_meetings() {
    let mut meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    meeting.user_id = user(ARCHIVED_EVENT_CREATOR).to_string();
    meeting.channel_id = Some(ARCHIVED_EVENT_CHANNEL_ID);
    meeting.channel_call_id = Some(ARCHIVED_EVENT_CALL_ID);
    meeting.call_id = Some(ARCHIVED_EVENT_CALL_ID);
    let mut repo = MockCallRepository::new();
    repo.expect_get_meeting()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
    let service = build_webhook_service(
        repo,
        MockCallRtcClient::new(),
        RecordingEventBroker::default(),
    );
    let result = service
        .invite_to_meeting(
            user(ARCHIVED_EVENT_CREATOR),
            token,
            "ada@example.com".to_string(),
        )
        .await;
    assert!(matches!(result, Err(CallError::Forbidden(_))));
}

#[tokio::test]
async fn token_mint_failure_releases_the_pending_guest_row() {
    let mut meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    let mut active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    active.channel_id = None;
    meeting.call_id = Some(active.id);
    let mut repo = MockCallRepository::new();
    repo.expect_get_meeting()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(meeting)) }));
    repo.expect_get_call_by_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
    repo.expect_add_guest()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    // The never-connected guest must be marked left so the row cannot hold
    // the call open (no webhook will ever fire for it).
    repo.expect_reconcile_guest()
        .times(1)
        .returning(|call_id, _, joined| {
            assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
            assert!(!joined);
            Box::pin(async { Ok(()) })
        });
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_generate_guest_token()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Err(anyhow::anyhow!("mint failed")) }));
    let service = build_webhook_service(repo, rtc, RecordingEventBroker::default());
    let result = service
        .join_meeting_guest(
            token,
            crate::domain::meetings::GuestJoinRequest {
                display_name: "Ada".to_string(),
            },
        )
        .await;
    assert!(matches!(result, Err(CallError::Internal(_))));
}

#[tokio::test]
async fn guest_webhook_events_reconcile_join_and_leave() {
    for (event_type, joined) in [("participant_joined", true), ("participant_left", false)] {
        let mut active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
        active.channel_id = None;
        let guest_id = GuestId::generate();
        let mut repo = MockCallRepository::new();
        repo.expect_get_call_by_room_name()
            .times(1)
            .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
        repo.expect_reconcile_guest()
            .times(1)
            .returning(move |call_id, guest, was_join| {
                assert_eq!(*call_id, ARCHIVED_EVENT_CALL_ID);
                assert_eq!(guest, guest_id);
                assert_eq!(was_join, joined);
                Box::pin(async { Ok(()) })
            });
        if !joined {
            // A guest leaving runs the room-empty check; someone remains.
            repo.expect_get_participant_count()
                .times(1)
                .returning(|_| Box::pin(async { Ok(1) }));
        }
        let event = CallWebhookEvent {
            event: event_type.to_string(),
            id: "evt".to_string(),
            room_name: Some(ARCHIVED_EVENT_ROOM_NAME.to_string()),
            participant_identity: None,
            bot_identity: None,
            guest_identity: Some(guest_id),
            egress_id: None,
            file_url: None,
            created_at: 0,
        };
        let mut rtc = MockCallRtcClient::new();
        rtc.expect_receive_webhook()
            .times(1)
            .return_once(move |_, _| Ok(event));
        let service = build_webhook_service(repo, rtc, RecordingEventBroker::default());
        service
            .process_webhook_event("webhook-body", "webhook-token")
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn mixed_call_archives_only_after_both_users_and_guests_leave() {
    // Last Macro user leaves while a guest is still connected: the call must
    // stay open. The guest's later departure archives it.
    let mut active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    active.channel_id = None;
    let second_leg = active.clone();
    let mut archived =
        archived_call_for_event(ARCHIVED_EVENT_CREATOR, &[ARCHIVED_EVENT_CREATOR], true);
    archived.channel_id = None;
    let guest_id = GuestId::generate();

    let mut repo = MockCallRepository::new();
    // The user's departure leaves the guest connected (1); the guest's
    // departure empties the room (0).
    let mut counts = vec![1i64, 0].into_iter();
    repo.expect_get_call_by_room_name()
        .times(2)
        .returning(move |_| {
            let call = second_leg.clone();
            Box::pin(async move { Ok(Some(call)) })
        });
    repo.expect_remove_participant()
        .times(1)
        .returning(|_, _| Box::pin(async { Ok(()) }));
    repo.expect_reconcile_guest()
        .times(1)
        .returning(|_, _, _| Box::pin(async { Ok(()) }));
    repo.expect_get_participant_count()
        .times(2)
        .returning(move |_| {
            let count = counts.next().unwrap_or(0);
            Box::pin(async move { Ok(count) })
        });
    repo.expect_archive_call_if_empty()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(archived)) }));

    let user_left = CallWebhookEvent {
        event: "participant_left".to_string(),
        id: "evt-user".to_string(),
        room_name: Some(ARCHIVED_EVENT_ROOM_NAME.to_string()),
        participant_identity: Some(user(ARCHIVED_EVENT_CREATOR).into_owned()),
        bot_identity: None,
        guest_identity: None,
        egress_id: None,
        file_url: None,
        created_at: 0,
    };
    let guest_left = CallWebhookEvent {
        guest_identity: Some(guest_id),
        participant_identity: None,
        bot_identity: None,
        id: "evt-guest".to_string(),
        ..user_left.clone()
    };
    let mut webhooks = vec![user_left, guest_left].into_iter();
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_receive_webhook()
        .times(2)
        .returning(move |_, _| Ok(webhooks.next().expect("two webhook deliveries")));
    rtc.expect_delete_room()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    let events = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc, events.clone());

    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .unwrap();
    assert!(events.events().is_empty());
    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await
        .unwrap();
    assert_eq!(events.events().len(), 1);
}

#[tokio::test]
async fn meeting_leave_rejects_a_token_for_another_invitation() {
    let meeting = invitation_for_test();
    let wrong_token = crate::domain::meetings::MeetingToken::generate();
    let active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, None);
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
    repo.expect_get_meeting_for_call()
        .times(1)
        .return_once(move |_, _| Box::pin(async move { Ok(Some(meeting)) }));
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_verify_access_token().times(1).return_once(|_| {
        Ok(crate::domain::models::VerifiedRingToken {
            identity: GuestId::generate().to_string(),
            room: Some(ARCHIVED_EVENT_ROOM_NAME.to_string()),
        })
    });
    let service = build_webhook_service(repo, rtc, RecordingEventBroker::default());
    assert!(matches!(
        service.leave_meeting(wrong_token, "rtc-token").await,
        Err(CallError::Auth)
    ));
}

#[tokio::test]
async fn last_guest_leaving_archives_call_and_stops_recording() {
    let meeting = invitation_for_test();
    let token = meeting.share_token.clone();
    let mut active = active_call_for_archived_event(ARCHIVED_EVENT_CREATOR, Some("recording"));
    active.channel_id = None;
    let mut archived =
        archived_call_for_event(ARCHIVED_EVENT_CREATOR, &[ARCHIVED_EVENT_CREATOR], true);
    archived.channel_id = None;
    let guest_id = GuestId::generate();
    let identity = guest_id.to_string();
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_by_room_name()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(active)) }));
    repo.expect_get_meeting_for_call()
        .times(1)
        .return_once(move |_, include_cancelled| {
            // Connected participants of a revoked invitation must still leave.
            assert!(include_cancelled);
            Box::pin(async move { Ok(Some(meeting)) })
        });
    repo.expect_reconcile_guest()
        .times(1)
        .returning(move |call, guest, joined| {
            assert_eq!(*call, ARCHIVED_EVENT_CALL_ID);
            assert_eq!(guest, guest_id);
            assert!(!joined);
            Box::pin(async { Ok(()) })
        });
    repo.expect_get_participant_count()
        .times(1)
        .returning(|_| Box::pin(async { Ok(0) }));
    repo.expect_archive_call_if_empty()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(archived)) }));
    let mut rtc = MockCallRtcClient::new();
    rtc.expect_verify_access_token()
        .times(1)
        .return_once(move |_| {
            Ok(crate::domain::models::VerifiedRingToken {
                identity,
                room: Some(ARCHIVED_EVENT_ROOM_NAME.to_string()),
            })
        });
    rtc.expect_remove_guest().never();
    rtc.expect_stop_egress().times(1).returning(|id| {
        assert_eq!(id, "recording");
        Box::pin(async { Ok(()) })
    });
    rtc.expect_delete_room()
        .times(1)
        .returning(|_| Box::pin(async { Ok(()) }));
    let events = RecordingEventBroker::default();
    let service = build_webhook_service(repo, rtc, events.clone());
    assert!(
        service
            .leave_meeting(token, "rtc-token")
            .await
            .unwrap()
            .call_ended
    );
    assert_eq!(events.events().len(), 1);
}

#[tokio::test]
async fn meeting_edits_propagate_owner_authorization_and_validated_metadata() {
    for allowed in [false, true] {
        let meeting = invitation_for_test();
        let id = meeting.id;
        let mut repo = MockCallRepository::new();
        repo.expect_update_meeting()
            .times(1)
            .return_once(move |meeting_id, actor, request| {
                assert_eq!(*meeting_id, id);
                assert_eq!(actor, user(ARCHIVED_EVENT_CREATOR).as_ref());
                assert_eq!(request.title.as_deref(), Some("New name"));
                Box::pin(async move { Ok(allowed.then_some(meeting)) })
            });
        let service = build_webhook_service(
            repo,
            MockCallRtcClient::new(),
            RecordingEventBroker::default(),
        );
        let result = service
            .update_meeting(
                user(ARCHIVED_EVENT_CREATOR),
                &id,
                crate::domain::meetings::UpdateMeetingRequest {
                    clear_schedule: false,
                    title: Some(" New name ".to_string()),
                    scheduled_start: None,
                    scheduled_end: None,
                },
            )
            .await;
        if allowed {
            assert!(result.is_ok());
        } else {
            assert!(matches!(result, Err(CallError::Forbidden(_))));
        }
    }
}

#[test]
fn summary_uses_guest_name_without_rewriting_account_identity() {
    let mut record = summarized_call_record(None);
    let guest_id = GuestId::generate();
    record.transcript[0].speaker_id = guest_id.to_string();
    let guests = vec![crate::domain::models::CallRecordGuest {
        id: guest_id,
        display_name: "Ada".to_string(),
        joined_at: Utc::now(),
        left_at: None,
    }];
    let transcript = super::summary_transcript(record.transcript.clone(), &guests);
    assert_eq!(transcript[0].speaker_id, "Ada (guest)");
    assert_eq!(record.transcript[0].speaker_id, guest_id.to_string());
}

#[tokio::test]
async fn sharing_a_cancelled_standalone_meeting_rejects_the_revoked_link() {
    let meeting = invitation_for_test();
    let mut record = call_record_for_mutation();
    record.channel_id = None;
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |_| Box::pin(async move { Ok(Some(record)) }));
    repo.expect_get_meeting_for_call()
        .times(1)
        .return_once(move |_, _| Box::pin(async move { Ok(Some(meeting)) }));
    repo.expect_get_meeting()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(None) }));
    let service = build_mutation_service(repo, RecordingEventBroker::default());
    let receipt = EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("editor@example.com"),
        &MUTATED_EVENT_CALL_ID.to_string(),
        EntityType::Call,
    );
    assert!(matches!(
        service.share_call(receipt).await,
        Err(CallError::NotFound(_))
    ));
}

#[tokio::test]
async fn call_record_query_service_reads_the_people_on_a_call() {
    use crate::domain::models::CallPeople;
    use crate::domain::ports::CallRecordQueryService;

    let people = CallPeople {
        user_ids: vec![user("rep@ours.com")],
        invitee_emails: vec!["buyer@acme.com".to_string()],
    };
    let mut repo = MockCallRepository::new();
    let stored = people.clone();
    repo.expect_get_call_record_people()
        .withf(|call_record_id| *call_record_id == SUMMARIZED_EVENT_CALL_ID)
        .returning(move |_| {
            let stored = stored.clone();
            Box::pin(async move { Ok(stored) })
        });

    let service = super::CallRecordQueryServiceImpl::new(repo);

    assert_eq!(
        service
            .get_call_record_people(SUMMARIZED_EVENT_CALL_ID)
            .await
            .unwrap(),
        people
    );
}

fn reader_receipt() -> EntityAccessReceipt<ViewAccessLevel> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        user("reader@example.com"),
        &MUTATED_EVENT_CALL_ID.to_string(),
        EntityType::Call,
    )
}

#[tokio::test]
async fn call_record_reader_names_the_channel_as_the_reader_sees_it() {
    use crate::domain::ports::CallRecordReader;

    let record = call_record_for_mutation();
    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(move |call_id| {
            assert_eq!(*call_id, MUTATED_EVENT_CALL_ID);
            Box::pin(async move { Ok(Some(record)) })
        });
    repo.expect_resolve_channel_name()
        .times(1)
        .returning(|channel_id, user_id| {
            assert_eq!(*channel_id, MUTATED_EVENT_CHANNEL_ID);
            assert_eq!(user_id.as_ref(), "macro|reader@example.com");
            Box::pin(async { Ok(Some("eng".to_string())) })
        });

    let record = super::CallRecordQueryServiceImpl::new(repo)
        .get_call_record(reader_receipt())
        .await
        .unwrap();
    assert_eq!(record.call_id, MUTATED_EVENT_CALL_ID);
    assert_eq!(record.channel_name.as_deref(), Some("eng"));
}

#[tokio::test]
async fn call_record_reader_reports_a_deleted_record_as_not_found() {
    use crate::domain::ports::CallRecordReader;

    let mut repo = MockCallRepository::new();
    repo.expect_get_call_record_by_call_id()
        .times(1)
        .return_once(|_| Box::pin(async { Ok(None) }));

    assert!(matches!(
        super::CallRecordQueryServiceImpl::new(repo)
            .get_call_record(reader_receipt())
            .await,
        Err(CallError::NotFound(_))
    ));
}

#[test]
fn native_call_fallback_persists_only_users_with_unhandled_platforms() {
    use notification::domain::models::{MobilePushRecipients, NativeCallPushResult};
    let fully_handled = user("fully@example.com");
    let ios_fallback = user("ios-fallback@example.com");
    let android_fallback = user("android-fallback@example.com");
    let result = NativeCallPushResult {
        delivered: MobilePushRecipients {
            ios: HashSet::from([fully_handled.clone(), android_fallback.clone()]),
            android: HashSet::from([fully_handled.clone(), ios_fallback.clone()]),
        },
        fully_delivered: HashSet::from([fully_handled.clone()]),
    };
    let fallback = exclude_voip_recipients(
        HashSet::from([
            fully_handled,
            ios_fallback.clone(),
            android_fallback.clone(),
        ]),
        &result.fully_delivered,
    );
    assert_eq!(fallback, HashSet::from([ios_fallback, android_fallback]));
}
