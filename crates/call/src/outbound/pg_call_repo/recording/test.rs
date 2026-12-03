use std::ops::Deref;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::super::test::{CALL1, CH2, USER_B, insert_user_mapping, repo};
use crate::domain::meetings::{Meeting, MeetingToken};
use crate::domain::models::CallRecordingSettings;
use crate::domain::ports::CallRepository;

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
        Some(OFF_ASKING_CONSENT)
    );
    // A call that predates the setting reads as recorded, asking nobody to agree.
    assert_eq!(
        repo.get_call_recording(&CALL1).await?,
        Some(CallRecordingSettings::default())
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
        Some(OFF_ASKING_CONSENT)
    );
    Ok(())
}
