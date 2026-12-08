//! End to end through the call service and the real Postgres repository: a
//! scheduled meeting that empties ends its RTC session as any call does, and
//! a rejoin through its link before the scheduled end continues the same call
//! in a new room.

use std::collections::VecDeque;

use tokio::sync::mpsc;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::pg_call_repo::PgCallRepo;
use call_core::meetings::{
    CreateMeetingRequest, GuestId, MeetingCallAllocation, MeetingRtcParticipant,
};
use call_core::models::{
    CallError, CallRecordTranscriptSegment, CallRecordingSettings, CallWebhookEvent,
    EgressS3Config, LeaveCallResponse, LiveCallParticipant, RtcRoom, TranscriptSegmentRequest,
    VerifiedRingToken, VoipPushPayloadRequest,
};
use call_core::ports::{
    CallRepository, CallRtcClient, CallService, CallSummarizer, MockCallRtcClient,
    NoOpVoiceRepository,
};
use call_core::service::{CallServiceImpl, NoopCallSummarizer};
use chrono::Utc;
use connection_core::models::{ConnectionError, InvalidationEvent};
use connection_core::ports::ConnectionService;
use entity_access_core::ports::NoOpEntityAccessService;
use entity_access_core::service::EntityAccessServiceImpl;
use entity_access_outbound::PgAccessRepository;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::{EventBrokerError, MacroEvent, MacroEventBroker};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::apple::VoipPushPayload;
use notification_core::service::NotificationIngress;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

fn user(email: &'static str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email(email).unwrap()
}

async fn insert_user_mapping(
    pool: &Pool<Postgres>,
    user_id: &MacroUserIdStr<'_>,
    macro_user_id: Uuid,
) -> anyhow::Result<()> {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ($1, $2, $3, $4)
         ON CONFLICT (id) DO NOTHING",
        macro_user_id,
        user_id.as_ref(),
        user_id.email_str(),
        format!("cus_{macro_user_id}"),
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, "stripeCustomerId", macro_user_id)
           VALUES ($1, $2, $3, $4)
           ON CONFLICT (id) DO NOTHING"#,
        user_id.as_ref(),
        user_id.email_str(),
        format!("cus_{macro_user_id}"),
        macro_user_id,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// An event the service published.
#[derive(Clone, Debug)]
struct PublishedCallEvent {
    topic: &'static str,
    #[allow(dead_code, reason = "kept whole for failure output")]
    key: String,
    envelope: serde_json::Value,
}

/// Records every event the service publishes.
#[derive(Clone, Default)]
struct RecordingEventBroker {
    events: Arc<Mutex<Vec<PublishedCallEvent>>>,
    attempts: Arc<AtomicUsize>,
}

impl RecordingEventBroker {
    fn events(&self) -> Vec<PublishedCallEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.topic == "macro.calls")
            .cloned()
            .collect()
    }
}

impl MacroEventBroker for RecordingEventBroker {
    fn send_event<E: MacroEvent + ?Sized>(
        &self,
        event: &E,
    ) -> Result<tokio::task::JoinHandle<Result<(), EventBrokerError>>, EventBrokerError> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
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
struct RecordDepartures(mpsc::UnboundedSender<(Vec<String>, serde_json::Value)>);

impl ConnectionService for RecordDepartures {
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
        if message_type == "call_participant_left" {
            self.0
                .send((users.iter().map(ToString::to_string).collect(), message))
                .expect("departure receiver is alive");
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct StubNotificationIngress;

impl NotificationIngress for StubNotificationIngress {
    async fn send_notification<
        'a,
        T: notification_core::models::Notification + Clone + 'static,
        U: serde::Serialize + Send + Sync + 'static,
    >(
        &'a self,
        _request: notification_core::models::request::SendNotificationRequest<'a, T, U>,
    ) -> Result<
        Option<notification_core::models::NotificationResult<'a>>,
        rootcause::Report<notification_core::service::SendNotificationError>,
    > {
        Ok(None)
    }
}

#[derive(Clone, Copy)]
struct StubRecordingStorage;

impl call_core::ports::RecordingStorage for StubRecordingStorage {
    async fn open_recording(
        &self,
        _recording_key: &str,
    ) -> anyhow::Result<Option<call_core::ports::RecordingDownload>> {
        Ok(None)
    }

    async fn presign_recording_url(&self, _recording_key: &str) -> anyhow::Result<String> {
        unreachable!("recording reads are not exercised here")
    }

    async fn presign_recording_preview_url(&self, _preview_key: &str) -> anyhow::Result<String> {
        unreachable!("recording reads are not exercised here")
    }

    async fn delete_recording(&self, _recording_key: &str) -> anyhow::Result<()> {
        Ok(())
    }

    async fn delete_recording_preview(&self, _preview_key: &str) -> anyhow::Result<()> {
        Ok(())
    }
}

const HOST_ID: Uuid = Uuid::from_u128(0x5c4e_d000_0000_0000_0000_0000_0000_00a1);
const ATTENDEE_ID: Uuid = Uuid::from_u128(0x5c4e_d000_0000_0000_0000_0000_0000_00b2);
const HOST: &str = "scheduled-host@example.com";
const ATTENDEE: &str = "scheduled-attendee@example.com";

/// What the service asked of the RTC provider.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RtcRequest {
    CreateRoom(String),
    DeleteRoom(String),
    Transcription(String),
    Recording(String),
    StopRecording(String),
}

/// An RTC provider with empty rooms that reports every room and media
/// request, and delivers queued webhooks.
struct RecordingRtc {
    requests: mpsc::UnboundedSender<RtcRequest>,
    webhooks: Arc<Mutex<VecDeque<CallWebhookEvent>>>,
}

impl RecordingRtc {
    fn report(&self, request: RtcRequest) {
        self.requests.send(request).ok();
    }
}

impl CallRtcClient for RecordingRtc {
    async fn create_room(&self, room_name: &str) -> anyhow::Result<()> {
        self.report(RtcRequest::CreateRoom(room_name.to_string()));
        Ok(())
    }
    async fn prepare_room(&self, room_name: &str) -> anyhow::Result<()> {
        self.create_room(room_name).await
    }
    async fn delete_room(&self, room_name: &str) -> anyhow::Result<()> {
        self.report(RtcRequest::DeleteRoom(room_name.to_string()));
        Ok(())
    }
    async fn list_rooms(&self) -> anyhow::Result<Vec<RtcRoom>> {
        Ok(Vec::new())
    }
    async fn list_meeting_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<MeetingRtcParticipant>>> {
        Ok(None)
    }
    async fn list_live_participants(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<LiveCallParticipant>>> {
        Ok(None)
    }
    async fn generate_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<String> {
        Ok(format!("token:{room_name}:{participant_identity}"))
    }
    async fn generate_named_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
        _name: &str,
    ) -> anyhow::Result<String> {
        self.generate_token(room_name, participant_identity).await
    }
    async fn generate_program_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
        _program: &str,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        self.generate_token(room_name, participant_identity).await
    }
    async fn generate_bot_token(
        &self,
        room_name: &str,
        bot_id: bot_id::BotId,
        _name: Option<String>,
    ) -> anyhow::Result<String> {
        Ok(format!("bot-token:{room_name}:{bot_id:?}"))
    }
    async fn generate_guest_token(
        &self,
        room_name: &str,
        guest_id: GuestId,
        _display_name: &str,
    ) -> anyhow::Result<String> {
        Ok(format!("guest-token:{room_name}:{guest_id}"))
    }
    async fn remove_guest(&self, _room_name: &str, _guest_id: GuestId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn remove_bot(&self, _room_name: &str, _bot_id: bot_id::BotId) -> anyhow::Result<()> {
        Ok(())
    }
    async fn build_voip_push_payloads<'a>(
        &self,
        _request: VoipPushPayloadRequest<'a>,
    ) -> Vec<(MacroUserIdStr<'static>, VoipPushPayload)> {
        Vec::new()
    }
    async fn remove_participant<'a>(
        &self,
        _room_name: &str,
        _participant_identity: MacroUserIdStr<'a>,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn list_participant_identities(
        &self,
        _room_name: &str,
    ) -> anyhow::Result<Option<Vec<String>>> {
        Ok(Some(Vec::new()))
    }
    async fn start_room_composite_egress(
        &self,
        room_name: &str,
        _s3_config: &EgressS3Config,
    ) -> anyhow::Result<String> {
        self.report(RtcRequest::Recording(room_name.to_string()));
        Ok(format!("egress:{room_name}"))
    }
    async fn stop_egress(&self, egress_id: &str) -> anyhow::Result<()> {
        self.report(RtcRequest::StopRecording(egress_id.to_string()));
        Ok(())
    }
    fn receive_webhook(
        &self,
        _body: &str,
        _auth_token: &str,
    ) -> Result<CallWebhookEvent, CallError> {
        self.webhooks
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(CallError::Auth)
    }
    fn verify_access_token(&self, _token: &str) -> anyhow::Result<VerifiedRingToken> {
        anyhow::bail!("ring tokens are not used by meeting joins")
    }
    async fn dispatch_transcription_agent(&self, room_name: &str) -> anyhow::Result<()> {
        self.report(RtcRequest::Transcription(room_name.to_string()));
        Ok(())
    }
    async fn stop_transcription(&self, _room_name: &str) -> anyhow::Result<()> {
        Ok(())
    }
    async fn announce_recording_stopped(
        &self,
        _room_name: &str,
        _resume_failed: bool,
    ) -> anyhow::Result<()> {
        Ok(())
    }
    async fn announce_recording_resumed(
        &self,
        _room_name: &str,
        _consent_required: bool,
    ) -> anyhow::Result<()> {
        Ok(())
    }
}

struct Harness {
    service: CallServiceImpl<
        PgCallRepo,
        RecordingRtc,
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        NoopCallSummarizer,
        (),
        NoOpVoiceRepository,
        RecordingEventBroker,
    >,
    requests: mpsc::UnboundedReceiver<RtcRequest>,
    webhooks: Arc<Mutex<VecDeque<CallWebhookEvent>>>,
    events: RecordingEventBroker,
    host: MacroUserIdStr<'static>,
    attendee: MacroUserIdStr<'static>,
}

impl Harness {
    async fn new(pool: &Pool<Postgres>) -> anyhow::Result<Self> {
        let host = user(HOST);
        let attendee = user(ATTENDEE);
        insert_user_mapping(pool, &host, HOST_ID).await?;
        insert_user_mapping(pool, &attendee, ATTENDEE_ID).await?;
        let (sender, requests) = mpsc::unbounded_channel();
        let events = RecordingEventBroker::default();
        let webhooks = Arc::new(Mutex::new(VecDeque::new()));
        let service = CallServiceImpl::new(
            PgCallRepo::new(
                pool.clone(),
                std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
                    pool.clone(),
                )),
            ),
            RecordingRtc {
                requests: sender,
                webhooks: webhooks.clone(),
            },
            StubConnectionService,
            NoOpEntityAccessService,
            StubNotificationIngress,
            StubRecordingStorage,
            "wss://livekit.example.com",
        )
        .with_egress(EgressS3Config {
            bucket: "recordings".into(),
            region: "test".into(),
            access_key: "test".into(),
            secret: "test".into(),
        })
        .with_event_broker(events.clone());
        Ok(Self {
            service,
            requests,
            webhooks,
            events,
            host,
            attendee,
        })
    }

    /// Waits until the provider has seen every one of `expected`, in any order.
    async fn expect_rtc(&mut self, expected: &[RtcRequest]) {
        let mut missing = expected.to_vec();
        let wait = async {
            while !missing.is_empty() {
                let request = self.requests.recv().await.expect("the RTC client is alive");
                if let Some(index) = missing.iter().position(|wanted| *wanted == request) {
                    missing.swap_remove(index);
                }
            }
        };
        tokio::time::timeout(std::time::Duration::from_secs(5), wait)
            .await
            .unwrap_or_else(|_| panic!("RTC requests never made: {missing:?}"));
    }

    fn deliver_webhook(&self, event: &str, room_name: &str, participant: Option<&'static str>) {
        self.webhooks.lock().unwrap().push_back(CallWebhookEvent {
            event: event.to_string(),
            id: format!("{event}-{room_name}"),
            room_name: Some(room_name.to_string()),
            participant_identity: participant.map(|email| user(email).into_owned()),
            guest_identity: None,
            bot_identity: None,
            egress_id: None,
            file_url: None,
            created_at: Utc::now().timestamp(),
        });
    }

    fn published(&self, event_type: &str, call_id: Uuid) -> usize {
        self.events
            .events()
            .iter()
            .filter(|event| {
                event.envelope["event_type"] == event_type && event.key == call_id.to_string()
            })
            .count()
    }

    async fn scheduled_meeting(&self) -> anyhow::Result<call_core::meetings::Meeting> {
        let now = Utc::now();
        Ok(self
            .service
            .create_meeting(
                self.host.copied(),
                CreateMeetingRequest {
                    preparation_id: None,
                    title: Some("Weekly review".to_string()),
                    scheduled_start: Some(now - chrono::Duration::minutes(5)),
                    scheduled_end: Some(now + chrono::Duration::minutes(55)),
                },
            )
            .await?)
    }

    async fn leave(
        &self,
        call_id: Uuid,
        who: MacroUserIdStr<'_>,
    ) -> anyhow::Result<LeaveCallResponse> {
        Ok(self.service.leave_call(&call_id, who).await?)
    }
}

async fn records_for_meeting(pool: &Pool<Postgres>, meeting_id: Uuid) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_records WHERE meeting_id = $1"#,
        meeting_id
    )
    .fetch_one(pool)
    .await?)
}

async fn live_room(pool: &Pool<Postgres>, call_id: Uuid) -> anyhow::Result<Option<String>> {
    Ok(
        sqlx::query_scalar!("SELECT room_name FROM calls WHERE id = $1", call_id)
            .fetch_optional(pool)
            .await?,
    )
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn standalone_participant_left_refreshes_only_direct_viewers(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::{MACRO_USER_A, MACRO_USER_B, MACRO_USER_C, USER_A, USER_B, USER_C};
    use std::collections::BTreeSet;

    insert_user_mapping(&pool, &USER_A, MACRO_USER_A).await?;
    insert_user_mapping(&pool, &USER_B, MACRO_USER_B).await?;
    insert_user_mapping(&pool, &USER_C, MACRO_USER_C).await?;
    let repo = super::repo(pool.clone());
    let meeting = repo.create_meeting(super::standalone_meeting()).await?;
    let MeetingCallAllocation::Started(call) = repo
        .get_or_create_meeting_call(
            &meeting.id,
            &Uuid::now_v7(),
            CallRecordingSettings::default(),
        )
        .await?
    else {
        panic!("expected a new standalone call");
    };
    repo.add_participant(&call.id, USER_B.copied()).await?;
    repo.add_participant(&call.id, USER_C.copied()).await?;
    sqlx::query(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
         VALUES ($1, 'call', $2, 'user', 'owner'), ($1, 'call', $3, 'user', 'view'),
                ($4, 'call', $5, 'user', 'owner')
         ON CONFLICT DO NOTHING",
    )
    .bind(call.id)
    .bind(USER_B.as_ref())
    .bind(USER_A.as_ref())
    .bind(Uuid::now_v7())
    .bind(USER_C.as_ref())
    .execute(&pool)
    .await?;

    let mut rtc = MockCallRtcClient::new();
    rtc.expect_receive_webhook()
        .once()
        .return_once(move |_, _| {
            Ok(CallWebhookEvent {
                event: "participant_left".into(),
                id: "standalone-departure".into(),
                room_name: Some(call.room_name),
                participant_identity: Some(USER_C.copied()),
                guest_identity: None,
                bot_identity: None,
                egress_id: None,
                file_url: None,
                created_at: Utc::now().timestamp(),
            })
        });
    let (sender, mut departures) = mpsc::unbounded_channel();
    let service: CallServiceImpl<_, _, _, _, _, _, NoopCallSummarizer> = CallServiceImpl::new(
        repo.clone(),
        rtc,
        RecordDepartures(sender),
        EntityAccessServiceImpl::new(PgAccessRepository::new(pool)),
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    );
    service
        .process_webhook_event("webhook-body", "webhook-token")
        .await?;
    assert_eq!(repo.get_participant_count(&call.id).await?, 1);

    let (recipients, message) =
        tokio::time::timeout(std::time::Duration::from_secs(5), departures.recv())
            .await?
            .expect("gateway received the committed departure");
    assert_eq!(message, serde_json::json!({ "call_id": call.id }));
    assert_eq!(
        recipients.into_iter().collect::<BTreeSet<_>>(),
        [USER_A.to_string(), USER_B.to_string()]
            .into_iter()
            .collect(),
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_scheduled_meeting_rejoined_before_its_end_is_one_call_in_two_rooms(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let mut harness = Harness::new(&pool).await?;
    let meeting = harness.scheduled_meeting().await?;
    let token = meeting.share_token.clone();

    // The host starts the call alone and leaves: the call ends like any
    // other, and its room and recording go with it.
    let first = harness
        .service
        .join_meeting(token.clone(), harness.host.copied())
        .await?;
    assert!(first.started);
    let call_id = first.call_id;
    let first_room = first.room_name.clone();
    harness
        .expect_rtc(&[
            RtcRequest::CreateRoom(first_room.clone()),
            RtcRequest::Transcription(first_room.clone()),
            RtcRequest::Recording(first_room.clone()),
        ])
        .await;
    assert!(
        harness
            .leave(call_id, harness.host.copied())
            .await?
            .call_ended
    );
    harness
        .expect_rtc(&[
            RtcRequest::StopRecording(format!("egress:{first_room}")),
            RtcRequest::DeleteRoom(first_room.clone()),
        ])
        .await;
    assert_eq!(live_room(&pool, call_id).await?, None);
    assert_eq!(records_for_meeting(&pool, meeting.id).await?, 1);

    // Someone else arrives through the link later in the slot: the same call
    // goes live again in a new room, with its own transcription and recording.
    let second = harness
        .service
        .join_meeting(token.clone(), harness.attendee.copied())
        .await?;
    assert_eq!(second.call_id, call_id);
    assert!(second.started);
    let second_room = second.room_name.clone();
    assert_ne!(second_room, first_room);
    assert_ne!(second_room, call_id.to_string());
    harness
        .expect_rtc(&[
            RtcRequest::CreateRoom(second_room.clone()),
            RtcRequest::Transcription(second_room.clone()),
            RtcRequest::Recording(second_room.clone()),
        ])
        .await;

    // Late webhooks from the first room never touch the live session.
    harness.deliver_webhook("room_finished", &first_room, None);
    harness
        .service
        .process_webhook_event("body", "token")
        .await?;
    harness.deliver_webhook("participant_left", &first_room, Some(HOST));
    harness
        .service
        .process_webhook_event("body", "token")
        .await?;
    assert_eq!(live_room(&pool, call_id).await?, Some(second_room.clone()));

    // The sweeper leaves the new session alone while it is settling in.
    harness.service.reconcile_stale_calls().await?;
    assert_eq!(live_room(&pool, call_id).await?, Some(second_room.clone()));

    // When it empties it ends too, and merges into the one record.
    assert!(
        harness
            .leave(call_id, harness.attendee.copied())
            .await?
            .call_ended
    );
    harness
        .expect_rtc(&[
            RtcRequest::StopRecording(format!("egress:{second_room}")),
            RtcRequest::DeleteRoom(second_room.clone()),
        ])
        .await;
    assert_eq!(live_room(&pool, call_id).await?, None);
    assert_eq!(records_for_meeting(&pool, meeting.id).await?, 1);
    let sessions = sqlx::query_scalar!(
        "SELECT room_name FROM call_record_sessions WHERE call_record_id = $1",
        call_id
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(sessions, vec![second_room.clone()]);

    // Each session's recording is a part of the one record: the first
    // session's (the record's own) and the second's, which its recorder
    // attached to.
    let parts = sqlx::query!(
        "SELECT part_index, egress_id FROM call_recording_parts WHERE call_id = $1 ORDER BY part_index",
        call_id
    )
    .fetch_all(&pool)
    .await?
    .into_iter()
    .map(|part| (part.part_index, part.egress_id))
    .collect::<Vec<_>>();
    assert_eq!(
        parts,
        vec![
            (0, Some(format!("egress:{first_room}"))),
            (1, Some(format!("egress:{second_room}")))
        ]
    );

    // One call started; each session's end archived it.
    assert_eq!(harness.published("call.started", call_id), 1);
    assert_eq!(harness.published("call.record_archived", call_id), 2);

    // Once the slot is over, the link starts a new call.
    sqlx::query!(
        "UPDATE call_meetings SET scheduled_start = now() - interval '2 hours', scheduled_end = now() - interval '1 hour' WHERE id = $1",
        meeting.id
    )
    .execute(&pool)
    .await?;
    let next = harness
        .service
        .join_meeting(token, harness.host.copied())
        .await?;
    assert!(next.started);
    assert_ne!(next.call_id, call_id);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn an_instant_meeting_rejoined_is_two_calls(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let harness = Harness::new(&pool).await?;
    let meeting = harness
        .service
        .create_meeting(
            harness.host.copied(),
            CreateMeetingRequest {
                preparation_id: None,
                title: None,
                scheduled_start: None,
                scheduled_end: None,
            },
        )
        .await?;
    let token = meeting.share_token.clone();
    let first = harness
        .service
        .join_meeting(token.clone(), harness.host.copied())
        .await?;
    assert!(
        harness
            .leave(first.call_id, harness.host.copied())
            .await?
            .call_ended
    );

    let second = harness
        .service
        .join_meeting(token, harness.host.copied())
        .await?;
    assert!(second.started);
    assert_ne!(second.call_id, first.call_id);
    assert!(
        harness
            .leave(second.call_id, harness.host.copied())
            .await?
            .call_ended
    );
    assert_eq!(records_for_meeting(&pool, meeting.id).await?, 2);
    Ok(())
}

/// Summarizes any transcript, and counts the calls.
#[derive(Clone, Default)]
struct CountingSummarizer {
    lines_seen: Arc<Mutex<Vec<usize>>>,
}

impl CallSummarizer for CountingSummarizer {
    type Err = anyhow::Error;

    async fn summarize_call(
        &self,
        _call_id: &Uuid,
        transcript: Vec<CallRecordTranscriptSegment>,
    ) -> Result<Option<String>, Self::Err> {
        self.lines_seen.lock().unwrap().push(transcript.len());
        Ok(Some(format!("A call of {} lines.", transcript.len())))
    }

    async fn generate_call_name(
        &self,
        _call_id: &Uuid,
        _summary: &str,
    ) -> Result<Option<String>, Self::Err> {
        Ok(None)
    }

    async fn generate_custom_speakers(
        &self,
        _transcript: Vec<call_core::models::EnrichedCallTranscript>,
        _candidate_speakers: Vec<MacroUserIdStr<'static>>,
    ) -> Result<Vec<call_core::models::CallTranscriptCustomSpeakerResult>, Self::Err> {
        Ok(Vec::new())
    }
}

fn transcript_line(segment_id: &str, speaker: &'static str) -> TranscriptSegmentRequest {
    let now = Utc::now();
    TranscriptSegmentRequest {
        segment_id: segment_id.to_string(),
        speaker_id: user(speaker).to_string(),
        diarized_speaker_id: None,
        content: segment_id.to_string(),
        started_at: now,
        ended_at: Some(now),
        is_final: true,
        stream_started_at: None,
        embedding: None,
    }
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn an_earlier_sessions_summary_never_describes_the_resumed_session(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let harness = Harness::new(&pool).await?;
    let repo = PgCallRepo::new(
        pool.clone(),
        std::sync::Arc::new(channels_outbound::channel_name::PgChannelNames::new(
            pool.clone(),
        )),
    );
    let summarizer = CountingSummarizer::default();
    let (requests, _) = mpsc::unbounded_channel();
    let summarizing = CallServiceImpl::new(
        repo.clone(),
        RecordingRtc {
            requests,
            webhooks: Arc::default(),
        },
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        StubRecordingStorage,
        "wss://livekit.example.com",
    )
    .with_summarizer(summarizer.clone());

    // The first session ends with a line said, and the meeting is rejoined
    // before that session's summary is written.
    let meeting = harness.scheduled_meeting().await?;
    let token = meeting.share_token.clone();
    let first = harness
        .service
        .join_meeting(token.clone(), harness.host.copied())
        .await?;
    repo.create_transcript_segment(
        &first.call_id,
        &first.room_name,
        &transcript_line("first-session", HOST),
        None,
    )
    .await?;
    assert!(
        harness
            .leave(first.call_id, harness.host.copied())
            .await?
            .call_ended
    );
    let second = harness
        .service
        .join_meeting(token, harness.attendee.copied())
        .await?;
    assert_eq!(second.call_id, first.call_id);
    repo.create_transcript_segment(
        &second.call_id,
        &second.room_name,
        &transcript_line("second-session", ATTENDEE),
        None,
    )
    .await?;

    // The record reads as the live call: there is nothing to summarize yet.
    summarizing.summarize_call(&first.call_id).await?;
    assert!(summarizer.lines_seen.lock().unwrap().is_empty());
    let summary = sqlx::query_scalar!(
        "SELECT summary FROM call_records WHERE id = $1",
        first.call_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(summary, None);

    // Once the second session merges, the summary covers both.
    assert!(
        harness
            .leave(second.call_id, harness.attendee.copied())
            .await?
            .call_ended
    );
    summarizing.summarize_call(&first.call_id).await?;
    assert_eq!(*summarizer.lines_seen.lock().unwrap(), vec![2]);
    let summary = sqlx::query_scalar!(
        "SELECT summary FROM call_records WHERE id = $1",
        first.call_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(summary.as_deref(), Some("A call of 2 lines."));
    Ok(())
}
