use std::ops::Deref;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::super::test::{CALL1, CH2, USER_B, insert_user_mapping, repo};
use crate::domain::meetings::{Meeting, MeetingToken};
use crate::domain::models::{CallRecordingSettings, TranscriptSegmentRequest};
use crate::domain::ports::CallRepository;
use crate::outbound::pg_call_repo::PgCallRepo;

const OFF_ASKING_CONSENT: CallRecordingSettings = CallRecordingSettings {
    recording_enabled: false,
    require_consent: true,
};

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn settings_default_to_recording_without_consent_until_changed(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_user_mapping(&pool, &USER_B, Uuid::now_v7()).await?;
    let repo = repo(pool);

    assert_eq!(
        repo.get_recording_settings(USER_B.as_ref()).await?,
        CallRecordingSettings {
            recording_enabled: true,
            require_consent: false,
        }
    );

    repo.set_recording_settings(USER_B.as_ref(), OFF_ASKING_CONSENT)
        .await?;
    assert_eq!(
        repo.get_recording_settings(USER_B.as_ref()).await?,
        OFF_ASKING_CONSENT
    );

    // Saving again replaces the row rather than failing on it.
    repo.set_recording_settings(USER_B.as_ref(), CallRecordingSettings::default())
        .await?;
    assert_eq!(
        repo.get_recording_settings(USER_B.as_ref()).await?,
        CallRecordingSettings::default()
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_channel_call_keeps_the_choices_it_started_with(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = Uuid::now_v7();
    repo.create_call(
        &id,
        &CH2,
        "room-ch2",
        USER_B.deref().copied(),
        false,
        OFF_ASKING_CONSENT,
    )
    .await?
    .expect("call created");

    assert_eq!(
        repo.get_call_recording(&id).await?,
        Some(OFF_ASKING_CONSENT.into())
    );
    // A call that predates the setting reads as recorded, asking nobody to agree.
    assert_eq!(
        repo.get_call_recording(&CALL1).await?,
        Some(CallRecordingSettings::default().into())
    );

    let live = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    assert!(!live.recording_enabled);

    // The archived record still says it was not recorded.
    repo.archive_call(&id).await?;
    assert_eq!(repo.get_call_recording(&id).await?, None);
    let archived = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert!(!archived.recording_enabled);
    let fixture = repo
        .get_call_record_by_call_id(&CALL1)
        .await?
        .expect("fixture call");
    assert!(fixture.recording_enabled);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_meeting_call_keeps_the_choices_it_started_with(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    insert_user_mapping(&pool, &USER_B, Uuid::now_v7()).await?;
    let repo = repo(pool);
    let meeting = repo
        .create_meeting(Meeting {
            id: Uuid::now_v7(),
            share_token: MeetingToken::generate(),
            title: "Quick call".to_string(),
            scheduled_start: None,
            scheduled_end: None,
            channel_id: None,
            channel_call_id: None,
            call_id: None,
            user_id: USER_B.to_string(),
        })
        .await?;

    let (call, created) = repo
        .get_or_create_meeting_call(&meeting.id, &Uuid::now_v7(), OFF_ASKING_CONSENT)
        .await?;

    assert!(created);
    assert_eq!(
        repo.get_call_recording(&call.id).await?,
        Some(OFF_ASKING_CONSENT.into())
    );
    Ok(())
}

async fn recorded_call(repo: &PgCallRepo) -> anyhow::Result<Uuid> {
    let id = Uuid::now_v7();
    repo.create_call(
        &id,
        &CH2,
        &id.to_string(),
        USER_B.deref().copied(),
        false,
        CallRecordingSettings::default(),
    )
    .await?
    .expect("call created");
    Ok(id)
}

fn segment(id: &str, content: &str) -> TranscriptSegmentRequest {
    serde_json::from_value(serde_json::json!({
        "segmentId": id,
        "speakerId": USER_B.as_ref(),
        "content": content,
        "startedAt": chrono::Utc::now(),
        "endedAt": chrono::Utc::now(),
        "isFinal": true,
    }))
    .expect("valid segment")
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn stopping_a_recording_keeps_its_first_time_and_returns_the_recorder(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = recorded_call(&repo).await?;
    assert!(repo.attach_meeting_recording(&id, "egress-1").await?);

    let first = repo.mark_recording_stopped(&id).await?.expect("live call");
    assert_eq!(first.egress_id.as_deref(), Some("egress-1"));
    let again = repo.mark_recording_stopped(&id).await?.expect("live call");
    assert_eq!(again.stopped_at, first.stopped_at);

    let recording = repo.get_call_recording(&id).await?.expect("live call");
    assert_eq!(recording.stopped_at, Some(first.stopped_at));
    assert!(!recording.is_recording());
    assert_eq!(repo.mark_recording_stopped(&Uuid::now_v7()).await?, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_recorder_started_after_the_stop_is_never_attached(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = recorded_call(&repo).await?;
    repo.mark_recording_stopped(&id).await?.expect("live call");

    assert!(!repo.attach_meeting_recording(&id, "late-egress").await?);
    assert_eq!(
        repo.get_call_by_id(&id).await?.expect("live").egress_id,
        None
    );

    // Nor once the call is archived, when its webhook links it by room.
    repo.archive_call(&id).await?;
    assert!(!repo.attach_meeting_recording(&id, "late-egress").await?);
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert_eq!(record.egress_id, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn the_part_recorded_before_the_stop_reaches_the_archived_record(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = recorded_call(&repo).await?;
    assert!(repo.attach_meeting_recording(&id, "egress-1").await?);
    repo.create_transcript_segment(&id, &segment("s1", "before the stop"), None)
        .await?;
    let stopped = repo.mark_recording_stopped(&id).await?.expect("live call");
    // The recorder's file lands while the call goes on.
    assert!(
        repo.set_active_call_recording_key("egress-1", "calls/room/recording.mp4")
            .await?
    );

    let live = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    assert_eq!(live.recording_stopped_at, Some(stopped.stopped_at));

    let archived = repo.archive_call(&id).await?;
    assert!(archived.has_recording);
    assert!(archived.recording_ready);
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert_eq!(record.egress_id.as_deref(), Some("egress-1"));
    assert_eq!(
        record.recording_key.as_deref(),
        Some("calls/room/recording.mp4")
    );
    assert_eq!(record.recording_stopped_at, Some(stopped.stopped_at));
    assert!(record.recording_enabled);
    let transcript: Vec<_> = record
        .transcript
        .iter()
        .map(|segment| segment.content.as_str())
        .collect();
    assert_eq!(transcript, vec!["before the stop"]);
    Ok(())
}
