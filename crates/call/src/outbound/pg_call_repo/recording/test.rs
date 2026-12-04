use std::ops::Deref;

use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::super::test::{
    CALL1, CALL1_ROOM, CH2, MACRO_USER_B, USER_B, USER_C, axis_unit_vector, insert_user_mapping,
    repo,
};
use crate::domain::meetings::{Meeting, MeetingCallAllocation, MeetingToken};
use crate::domain::models::VoiceSource;
use crate::domain::ports::VoiceRepository;
use crate::outbound::pg_voice_repo::PgVoiceRepo;
use chrono::SubsecRound;

use crate::domain::models::{
    CallRecordingPart, CallRecordingSettings, DiscardedPartFiles, RecordingPartFile,
    RecordingPartStarted, RecordingPeriod, ResumedCallRecording, TranscriptSegmentRequest,
};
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
    repo.archive_call(&id, "room-ch2").await?;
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

    let MeetingCallAllocation::Started(call) = repo
        .get_or_create_meeting_call(&meeting.id, &Uuid::now_v7(), OFF_ASKING_CONSENT)
        .await?
    else {
        panic!("expected a new call");
    };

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
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-1")
            .await?
    );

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

    assert!(
        !repo
            .attach_meeting_recording(&id, &id.to_string(), "late-egress")
            .await?
    );
    assert_eq!(
        repo.get_call_by_id(&id).await?.expect("live").egress_id,
        None
    );

    // Nor once the call is archived, when its webhook links it by room.
    repo.archive_call(&id, &id.to_string()).await?;
    assert!(
        !repo
            .attach_meeting_recording(&id, &id.to_string(), "late-egress")
            .await?
    );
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
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-1")
            .await?
    );
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment("s1", "before the stop"),
        None,
    )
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

    let archived = repo.archive_call(&id, &id.to_string()).await?;
    assert!(archived.egress_id.is_some());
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

async fn parts_of(pool: &Pool<Postgres>, id: Uuid) -> anyhow::Result<Vec<CallRecordingPart>> {
    Ok(super::read_recording_parts(pool, &id).await?)
}

fn started(answer: Option<ResumedCallRecording>) -> RecordingPartStarted {
    match answer {
        Some(ResumedCallRecording::Resumed(part)) => part,
        other => panic!("expected a resume, got {other:?}"),
    }
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn each_stop_and_resume_records_a_part_with_its_times_and_recorder(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    let created_at = repo.get_call_by_id(&id).await?.expect("live").created_at;
    assert_eq!(
        repo.resume_recording(&id).await?,
        Some(ResumedCallRecording::NeverStopped)
    );
    assert!(
        parts_of(&pool, id).await?.is_empty(),
        "a call never stopped has no parts"
    );
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );

    let first_stop = repo.mark_recording_stopped(&id).await?.expect("live call");
    assert_eq!(first_stop.egress_id.as_deref(), Some("egress-0"));
    let part_1 = started(repo.resume_recording(&id).await?);
    assert_eq!(part_1.part_index, 1);
    assert!(part_1.started_at >= first_stop.stopped_at);
    assert!(
        repo.attach_recording_part(&id, 1, "egress-1").await?,
        "the resumed part takes its recorder"
    );
    // Resuming again answers with the part that records now.
    assert_eq!(
        repo.resume_recording(&id).await?,
        Some(ResumedCallRecording::AlreadyRecording(
            RecordingPartStarted {
                egress_id: Some("egress-1".to_string()),
                ..part_1.clone()
            }
        ))
    );

    let second_stop = repo.mark_recording_stopped(&id).await?.expect("live call");
    assert_eq!(
        second_stop.egress_id.as_deref(),
        Some("egress-1"),
        "a later stop stops the resumed part's recorder"
    );
    let again = repo.mark_recording_stopped(&id).await?.expect("live call");
    assert_eq!(again, second_stop);
    let part_2 = started(repo.resume_recording(&id).await?);
    assert_eq!(part_2.part_index, 2);

    let recording = repo.get_call_recording(&id).await?.expect("live call");
    assert!(recording.is_recording());
    assert_eq!(
        recording.periods,
        vec![
            RecordingPeriod {
                started_at: created_at,
                stopped_at: Some(first_stop.stopped_at),
            },
            RecordingPeriod {
                started_at: part_1.started_at,
                stopped_at: Some(second_stop.stopped_at),
            },
            RecordingPeriod {
                started_at: part_2.started_at,
                stopped_at: None,
            },
        ]
    );
    let egresses: Vec<_> = parts_of(&pool, id)
        .await?
        .into_iter()
        .map(|part| (part.index, part.started_at, part.stopped_at))
        .collect();
    assert_eq!(egresses.len(), 3);
    // The call's own columns stay part 0's.
    assert_eq!(
        repo.get_call_by_id(&id)
            .await?
            .expect("live")
            .egress_id
            .as_deref(),
        Some("egress-0")
    );
    assert_eq!(repo.resume_recording(&Uuid::now_v7()).await?, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_recorder_for_a_part_that_already_stopped_is_refused(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    repo.mark_recording_stopped(&id).await?.expect("live call");
    started(repo.resume_recording(&id).await?);
    repo.mark_recording_stopped(&id).await?.expect("live call");

    assert!(!repo.attach_recording_part(&id, 1, "late-egress").await?);
    // Nor the call's first recorder starting late, now that it has parts,
    // even while a resumed part records.
    started(repo.resume_recording(&id).await?);
    assert!(
        !repo
            .attach_meeting_recording(&id, &id.to_string(), "first-late-egress")
            .await?
    );
    // A part takes one recorder: a second one is refused, the same one again
    // is fine.
    assert!(repo.attach_recording_part(&id, 2, "egress-2").await?);
    assert!(repo.attach_recording_part(&id, 2, "egress-2").await?);
    assert!(!repo.attach_recording_part(&id, 2, "another-egress").await?);
    let parts = parts_of(&pool, id).await?;
    assert_eq!(parts[1].index, 1);
    assert!(
        parts
            .iter()
            .all(|part| part.index != 1 || part.recording_key.is_none())
    );
    assert_eq!(
        repo.get_call_by_id(&id).await?.expect("live").egress_id,
        None
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn the_parts_reach_the_archived_record_with_files_that_finish_late(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    repo.mark_recording_stopped(&id).await?.expect("live call");
    started(repo.resume_recording(&id).await?);
    assert!(repo.attach_recording_part(&id, 1, "egress-1").await?);
    let part_1_started = chrono::Utc::now();
    assert!(
        repo.set_recording_started_at_by_egress_id("egress-1", part_1_started)
            .await?
    );
    // Part 0's file lands while the call goes on.
    assert_eq!(
        repo.set_recording_part_key("egress-0", "room/part-0.mp4")
            .await?
            .map(|file| file.archived),
        Some(false)
    );
    assert!(
        repo.set_active_call_recording_key("egress-0", "room/part-0.mp4")
            .await?
    );

    let archived = repo.archive_call(&id, &id.to_string()).await?;
    assert!(archived.recording_ready);
    // Part 1's recorder ends with the call, after it was archived.
    let file = repo
        .set_recording_part_key("egress-1", "room/part-1.mp4")
        .await?
        .expect("part 1");
    assert_eq!(
        file,
        RecordingPartFile {
            call_id: id,
            discarded: None,
            archived: true,
            channel_id: Some(CH2),
        }
    );
    assert_eq!(repo.set_recording_part_key("unknown", "x.mp4").await?, None);

    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert_eq!(record.recording_key.as_deref(), Some("room/part-0.mp4"));
    assert_eq!(record.recording_stopped_at, None);
    let parts: Vec<_> = record
        .recording_parts
        .iter()
        .map(|part| (part.index, part.recording_key.as_deref()))
        .collect();
    assert_eq!(
        parts,
        vec![(0, Some("room/part-0.mp4")), (1, Some("room/part-1.mp4"))]
    );
    let ended_at = record.ended_at.expect("ended");
    assert_eq!(
        record.recording_parts[1].stopped_at,
        Some(ended_at),
        "the part recording when the call ended stops with it"
    );
    assert_eq!(
        record.recording_parts[1].recording_started_at,
        Some(part_1_started.trunc_subsecs(6))
    );

    let deleted = repo.delete_call_record(&id).await?.expect("deleted");
    assert_eq!(
        deleted.part_recording_keys,
        vec!["room/part-0.mp4".to_string(), "room/part-1.mp4".to_string()]
    );
    assert!(parts_of(&pool, id).await?.is_empty());
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn each_part_is_anchored_on_its_own_first_audio(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    let mut first = segment("s1", "part 0");
    let first_audio = chrono::Utc::now().trunc_subsecs(6);
    first.stream_started_at = Some(first_audio);
    repo.create_transcript_segment(&id, &id.to_string(), &first, None)
        .await?;
    repo.mark_recording_stopped(&id).await?.expect("live call");
    let part_1 = started(repo.resume_recording(&id).await?);

    let mut later = segment("s2", "part 1");
    let later_audio = part_1.started_at + chrono::Duration::seconds(2);
    later.stream_started_at = Some(later_audio);
    repo.create_transcript_segment(&id, &id.to_string(), &later, None)
        .await?;

    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    assert_eq!(record.recording_started_at, Some(first_audio));
    assert_eq!(
        record.recording_parts[0].recording_started_at,
        Some(first_audio)
    );
    assert_eq!(
        record.recording_parts[1].recording_started_at,
        Some(later_audio)
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn one_stop_or_resume_holds_the_recording_at_a_time(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool);
    let id = recorded_call(&repo).await?;

    let until = repo.claim_recording_change(&id).await?.expect("free");
    assert_eq!(repo.claim_recording_change(&id).await?, None);
    // Letting go of a hold that isn't this one leaves it.
    repo.release_recording_change(&id, until - chrono::Duration::seconds(1))
        .await?;
    assert_eq!(repo.claim_recording_change(&id).await?, None);
    repo.release_recording_change(&id, until).await?;
    assert!(repo.claim_recording_change(&id).await?.is_some());
    assert_eq!(repo.claim_recording_change(&Uuid::now_v7()).await?, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn parts_go_with_their_call_however_it_is_deleted(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    // A live call deleted outright.
    let live = recorded_call(&repo).await?;
    repo.mark_recording_stopped(&live)
        .await?
        .expect("live call");
    assert_eq!(parts_of(&pool, live).await?.len(), 1);
    repo.delete_call(&live).await?;
    assert!(parts_of(&pool, live).await?.is_empty());

    // An archived record deleted by something other than its own delete
    // (a cascade, its call entity's trigger).
    let archived = recorded_call(&repo).await?;
    repo.mark_recording_stopped(&archived)
        .await?
        .expect("live call");
    started(repo.resume_recording(&archived).await?);
    repo.archive_call(&archived, &archived.to_string()).await?;
    assert_eq!(
        parts_of(&pool, archived).await?.len(),
        2,
        "archiving keeps the parts"
    );
    sqlx::query!("DELETE FROM call_records WHERE id = $1", archived)
        .execute(&pool)
        .await?;
    assert!(parts_of(&pool, archived).await?.is_empty());
    Ok(())
}

/// During a rolling deploy, a pod without parts may have stopped the call:
/// only `calls.recording_stopped_at` is set. A resume then stores the
/// stretch before that stop as part 0, from the call's own row.
#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_call_stopped_without_parts_resumes_with_part_0_from_its_row(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    let created_at = repo.get_call_by_id(&id).await?.expect("live").created_at;
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    let recorder_started = chrono::Utc::now().trunc_subsecs(6);
    assert!(
        repo.set_recording_started_at_by_egress_id("egress-0", recorder_started)
            .await?
    );
    assert!(
        repo.set_active_call_recording_key("egress-0", "room/part-0.mp4")
            .await?
    );
    // The older pod's stop: the column only, no part rows.
    let stopped_at = sqlx::query_scalar!(
        r#"
        UPDATE calls SET recording_stopped_at = now() WHERE id = $1
        RETURNING recording_stopped_at AS "stopped_at!"
        "#,
        id,
    )
    .fetch_one(&pool)
    .await?;
    assert!(parts_of(&pool, id).await?.is_empty());

    let part_1 = started(repo.resume_recording(&id).await?);

    assert_eq!(part_1.part_index, 1);
    let parts = parts_of(&pool, id).await?;
    assert_eq!(
        parts
            .iter()
            .map(|part| (
                part.index,
                part.started_at,
                part.stopped_at,
                part.recording_started_at,
                part.recording_key.clone()
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                0,
                created_at,
                Some(stopped_at),
                Some(recorder_started),
                Some("room/part-0.mp4".to_string())
            ),
            (1, part_1.started_at, None, None, None),
        ]
    );
    // Part 0's recorder is still found by its egress id.
    assert_eq!(
        repo.set_recording_part_key("egress-0", "room/part-0.mp4")
            .await?
            .map(|file| file.call_id),
        Some(id)
    );
    let recording = repo.get_call_recording(&id).await?.expect("live call");
    assert!(recording.is_recording());
    Ok(())
}

fn segment_said_at(
    id: &str,
    content: &str,
    at: chrono::DateTime<chrono::Utc>,
) -> TranscriptSegmentRequest {
    serde_json::from_value(serde_json::json!({
        "segmentId": id,
        "speakerId": USER_B.as_ref(),
        "content": content,
        "startedAt": at,
        "endedAt": at,
        "isFinal": true,
    }))
    .expect("valid segment")
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_discard_keeps_nothing_recorded_before_it_and_a_resume_records_afresh(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment("s1", "before the stop"),
        None,
    )
    .await?;
    repo.mark_recording_stopped(&id).await?.expect("live call");
    assert!(
        repo.set_active_call_recording_key("egress-0", "room/part-0.mp4")
            .await?
    );
    started(repo.resume_recording(&id).await?);
    assert!(repo.attach_recording_part(&id, 1, "egress-1").await?);
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment("s2", "after the resume"),
        None,
    )
    .await?;

    let discarded = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");
    assert!(discarded.newly_discarded);
    assert_eq!(discarded.parts, 2);
    assert_eq!(discarded.transcript_segments, 2);
    let part_0 = DiscardedPartFiles {
        call_id: id,
        part_index: 0,
        recording_key: Some("room/part-0.mp4".to_string()),
        preview_key: None,
    };
    let part_1 = DiscardedPartFiles {
        call_id: id,
        part_index: 1,
        recording_key: None,
        preview_key: None,
    };
    assert_eq!(discarded.files, vec![part_0.clone(), part_1.clone()]);
    assert_eq!(
        repo.list_discarded_files(10).await?,
        vec![part_0.clone(), part_1.clone()],
        "pending deletion until it is recorded"
    );

    let recording = repo.get_call_recording(&id).await?.expect("live call");
    assert!(
        recording.is_stopped(),
        "the discard stops the part recording now"
    );
    assert!(recording.is_discarded());
    assert_eq!(recording.discarded_at, Some(discarded.discarded_at));
    assert!(recording.stopped_at <= recording.discarded_at);
    let live = repo.get_call_by_id(&id).await?.expect("live");
    assert_eq!(live.egress_id, None, "the call forgets part 0's recorder");
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    assert_eq!(record.recording_key, None);
    assert!(record.recording_parts.is_empty());
    assert!(record.transcript.is_empty());

    // Asking again answers with the first discard, and the files still
    // pending: only part 0's delete was recorded.
    assert!(repo.mark_discarded_files_deleted(&part_0).await?);
    let again = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");
    assert!(!again.newly_discarded);
    assert_eq!(again.discarded_at, discarded.discarded_at);
    assert_eq!(again.transcript_segments, 0);
    assert_eq!(again.files, vec![part_1.clone()]);
    assert!(repo.mark_discarded_files_deleted(&part_1).await?);
    assert!(repo.list_discarded_files(10).await?.is_empty());

    // A resume records from then on, in a part after the discarded ones.
    let part_2 = started(repo.resume_recording(&id).await?);
    assert_eq!(part_2.part_index, 2);
    assert!(part_2.started_at >= discarded.discarded_at);
    assert!(repo.attach_recording_part(&id, 2, "egress-2").await?);
    let recording = repo.get_call_recording(&id).await?.expect("live call");
    assert!(recording.is_recording());
    assert!(!recording.is_discarded());
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment("s3", "after the discard"),
        None,
    )
    .await?;

    repo.archive_call(&id, &id.to_string()).await?;
    repo.set_recording_part_key("egress-2", "room/part-2.mp4")
        .await?
        .expect("part 2");
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert_eq!(record.egress_id, None);
    assert_eq!(record.recording_key, None);
    assert_eq!(record.preview_key, None);
    let parts: Vec<_> = record
        .recording_parts
        .iter()
        .map(|part| (part.index, part.recording_key.as_deref()))
        .collect();
    assert_eq!(parts, vec![(2, Some("room/part-2.mp4"))]);
    let transcript: Vec<_> = record
        .transcript
        .iter()
        .map(|segment| segment.content.as_str())
        .collect();
    assert_eq!(transcript, vec!["after the discard"]);

    assert_eq!(
        repo.discard_recording(&id, USER_B.as_ref()).await?,
        None,
        "only a live call"
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_recorder_that_finishes_after_the_discard_finds_its_part_discarded(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    let discarded = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");
    let [nothing_yet] = discarded.files.as_slice() else {
        panic!("expected part 0, got {:?}", discarded.files)
    };
    assert_eq!(nothing_yet.recording_key, None);
    assert!(repo.mark_discarded_files_deleted(nothing_yet).await?);

    // Its file lands after the discard, once the call is archived too, and
    // is pending deletion again.
    repo.archive_call(&id, &id.to_string()).await?;
    let late = DiscardedPartFiles {
        call_id: id,
        part_index: 0,
        recording_key: Some("room/part-0.mp4".to_string()),
        preview_key: None,
    };
    assert_eq!(
        repo.set_recording_part_key("egress-0", "room/part-0.mp4")
            .await?
            .and_then(|file| file.discarded),
        Some(late.clone())
    );
    assert_eq!(repo.list_discarded_files(10).await?, vec![late.clone()]);
    assert!(
        !repo.mark_discarded_files_deleted(nothing_yet).await?,
        "a delete of what the part named before keeps the late file pending"
    );
    assert!(repo.mark_discarded_files_deleted(&late).await?);
    assert!(repo.list_discarded_files(10).await?.is_empty());
    assert!(
        !repo
            .set_active_call_recording_key("egress-0", "room/part-0.mp4")
            .await?
    );
    assert_eq!(
        repo.set_recording_key_by_egress_id("egress-0", "room/part-0.mp4")
            .await?,
        None,
        "the record never names the discarded recorder"
    );
    assert!(
        !repo
            .attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert_eq!(record.egress_id, None);
    assert_eq!(record.recording_key, None);
    assert!(record.recording_parts.is_empty());

    // Deleting the record still finds the file, to delete it again.
    let deleted = repo.delete_call_record(&id).await?.expect("deleted");
    assert_eq!(
        deleted.part_recording_keys,
        vec!["room/part-0.mp4".to_string()]
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_transcript_segment_said_before_the_discard_is_refused_however_late_it_arrives(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    let said_before = chrono::Utc::now();
    let discarded = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");

    // Its ingest checked the recording before the discard and writes after.
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("late", "said before", said_before),
        None,
    )
    .await?;
    let after = discarded.discarded_at + chrono::Duration::seconds(1);
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("next", "said after", after),
        None,
    )
    .await?;

    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    let transcript: Vec<_> = record
        .transcript
        .iter()
        .map(|segment| segment.content.as_str())
        .collect();
    assert_eq!(transcript, vec!["said after"]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_start_up_recorder_refused_by_a_discard_goes_on_its_discarded_part(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    let room = id.to_string();
    // The discard lands between the recorder starting and its attach.
    repo.discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");
    assert!(
        !repo
            .attach_meeting_recording(&id, &room, "start-up-egress")
            .await?,
        "refused, so the caller stops it"
    );
    assert_eq!(
        repo.get_call_by_id(&id).await?.expect("live").egress_id,
        None
    );

    // Its file, uploaded once it stopped, is the discarded part's to delete.
    let file = repo
        .set_recording_part_key("start-up-egress", "room/start-up.mp4")
        .await?
        .and_then(|file| file.discarded);
    let pending = DiscardedPartFiles {
        call_id: id,
        part_index: 0,
        recording_key: Some("room/start-up.mp4".to_string()),
        preview_key: None,
    };
    assert_eq!(file, Some(pending.clone()));
    assert_eq!(repo.list_discarded_files(10).await?, vec![pending]);
    Ok(())
}

/// The ids of the voices left in the table, sorted.
async fn voice_ids(pool: &Pool<Postgres>) -> anyhow::Result<Vec<Uuid>> {
    let mut ids = sqlx::query_scalar!("SELECT id FROM voice")
        .fetch_all(pool)
        .await?;
    ids.sort();
    Ok(ids)
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_discard_deletes_the_voices_made_from_its_speech_and_keeps_the_others(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let voices = PgVoiceRepo::new(pool.clone());
    insert_user_mapping(&pool, &USER_B, MACRO_USER_B).await?;
    let id = recorded_call(&repo).await?;
    // The fixture's live call in another channel.
    let other_call = CALL1;
    let now = chrono::Utc::now();

    // Made from this call's speech, and matched since by another call's line
    // and enrolled for a user.
    let discarded = voices
        .upsert_voice(
            &axis_unit_vector(0),
            Some(VoiceSource {
                call_id: id,
                spoken_at: now,
            }),
        )
        .await?;
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("mine", "said here", now),
        Some(discarded),
    )
    .await?;
    repo.create_transcript_segment(
        &other_call,
        CALL1_ROOM,
        &segment_said_at("theirs", "said elsewhere", now),
        Some(discarded),
    )
    .await?;
    voices.link_user_voice(&MACRO_USER_B, &discarded).await?;
    // Made from another call's speech, from before this session started, and
    // from a user's own sample: none of them is this session's speech.
    let elsewhere = voices
        .upsert_voice(
            &axis_unit_vector(1),
            Some(VoiceSource {
                call_id: other_call,
                spoken_at: now,
            }),
        )
        .await?;
    let earlier_session = voices
        .upsert_voice(
            &axis_unit_vector(2),
            Some(VoiceSource {
                call_id: id,
                spoken_at: now - chrono::Duration::hours(1),
            }),
        )
        .await?;
    let enrolled = voices.upsert_voice(&axis_unit_vector(3), None).await?;

    let answer = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");

    assert_eq!(answer.voices, 1);
    let mut kept = vec![elsewhere, earlier_session, enrolled];
    kept.sort();
    assert_eq!(voice_ids(&pool).await?, kept);
    assert!(
        voices.get_user_voices(&MACRO_USER_B).await?.is_empty(),
        "the user's link to the deleted voice goes with it"
    );
    let other = repo
        .get_call_record_by_call_id(&other_call)
        .await?
        .expect("live record");
    let [line] = other.transcript.as_slice() else {
        panic!("the other call keeps its line")
    };
    assert_eq!(line.content, "said elsewhere");
    let voice_id = sqlx::query_scalar!(
        "SELECT voice_id FROM call_transcripts WHERE call_id = $1",
        other_call
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(voice_id, None, "without the deleted voice");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_segment_refused_by_the_discard_takes_the_voice_made_for_it_along(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let voices = PgVoiceRepo::new(pool.clone());
    let id = recorded_call(&repo).await?;
    let said_before = chrono::Utc::now();
    let discarded = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");

    // Ingest made its voice after the discard deleted the call's voices.
    let late = voices
        .upsert_voice(
            &axis_unit_vector(0),
            Some(VoiceSource {
                call_id: id,
                spoken_at: said_before,
            }),
        )
        .await?;
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("late", "said before", said_before),
        Some(late),
    )
    .await?;
    // One said after the discard keeps its voice.
    let after = discarded.discarded_at + chrono::Duration::seconds(1);
    let kept = voices
        .upsert_voice(
            &axis_unit_vector(1),
            Some(VoiceSource {
                call_id: id,
                spoken_at: after,
            }),
        )
        .await?;
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("next", "said after", after),
        Some(kept),
    )
    .await?;

    assert_eq!(voice_ids(&pool).await?, vec![kept]);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn the_record_says_who_deleted_its_recording_and_when(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    insert_user_mapping(&pool, &USER_B, MACRO_USER_B).await?;
    let id = recorded_call(&repo).await?;

    let discarded = repo
        .discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");
    assert_eq!(discarded.discarded_by, USER_B.as_ref());
    assert_eq!(discarded.discarded_by_macro_user_id, Some(MACRO_USER_B));
    // Asked again by anyone, the first discard and its user stand.
    let again = repo
        .discard_recording(&id, USER_C.as_ref())
        .await?
        .expect("live call");
    assert_eq!(again.discarded_by, USER_B.as_ref());

    let live = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("live record");
    assert_eq!(live.recording_discarded_at, Some(discarded.discarded_at));
    assert_eq!(
        live.recording_discarded_by.as_deref(),
        Some(USER_B.as_ref())
    );

    repo.archive_call(&id, &id.to_string()).await?;
    let record = repo
        .get_call_record_by_call_id(&id)
        .await?
        .expect("archived record");
    assert!(!record.is_active);
    assert_eq!(record.recording_discarded_at, Some(discarded.discarded_at));
    assert_eq!(
        record.recording_discarded_by.as_deref(),
        Some(USER_B.as_ref())
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn the_sweeper_takes_the_files_it_tried_longest_ago_first(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    assert!(
        repo.attach_meeting_recording(&id, &id.to_string(), "egress-0")
            .await?
    );
    repo.mark_recording_stopped(&id).await?.expect("live call");
    started(repo.resume_recording(&id).await?);
    repo.discard_recording(&id, USER_B.as_ref())
        .await?
        .expect("live call");

    // Two pending parts, one taken per sweep: a part whose delete failed goes
    // behind the one not tried yet, then they take turns.
    let first = repo.list_discarded_files(1).await?;
    let second = repo.list_discarded_files(1).await?;
    let third = repo.list_discarded_files(1).await?;
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    assert_ne!(first, second, "the untried part comes before a retry");
    assert_eq!(third, first, "then the one tried longest ago");
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_line_whose_voice_a_discard_deleted_meanwhile_is_kept_without_it(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let id = recorded_call(&repo).await?;
    // Ingest looked the voice up; a discard elsewhere deleted it since.
    let gone = Uuid::now_v7();
    repo.create_transcript_segment(
        &id,
        &id.to_string(),
        &segment_said_at("line", "still said", chrono::Utc::now()),
        Some(gone),
    )
    .await?;

    let voice_id = sqlx::query_scalar!(
        "SELECT voice_id FROM call_transcripts WHERE call_id = $1",
        id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(voice_id, None);
    Ok(())
}
