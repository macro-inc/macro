//! A scheduled meeting that empties and is rejoined before its end stays one
//! call: allocation resumes it in a new room, each later session records into
//! its own recording part, archival merges each later session into its
//! record, and late writers find a session by its room or egress.

use std::ops::Deref;

use chrono::{DateTime, TimeDelta, Utc};
use item_filters::CallStatus;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use sqlx::{Pool, Postgres};
use uuid::Uuid;

use super::super::test::{
    MACRO_USER_B, MACRO_USER_C, USER_B, USER_C, USER_D, insert_user_mapping, repo,
};
use crate::domain::meetings::{Meeting, MeetingCallAllocation, MeetingToken};
use crate::domain::models::{
    ArchivedCall, Call, CallError, CallRecordPage, CallRecordingSettings,
    DeletedCallRecordStorageKeys, DiscardedPartFiles, TranscriptSegmentRequest,
};
use crate::domain::ports::CallRepository;
use crate::outbound::pg_call_repo::PgCallRepo;

const MACRO_USER_D: Uuid = Uuid::from_u128(0xdddddddd_dddd_dddd_dddd_ddddddddddd4);
const MINUTE_MS: i64 = 60_000;

/// A scheduled meeting owned by user B that started 30 minutes ago and ends
/// in 30, with users C and D able to attend.
async fn scheduled_meeting(pool: &Pool<Postgres>, repo: &PgCallRepo) -> anyhow::Result<Meeting> {
    insert_user_mapping(pool, USER_B.deref(), MACRO_USER_B).await?;
    insert_user_mapping(pool, USER_C.deref(), MACRO_USER_C).await?;
    insert_user_mapping(pool, USER_D.deref(), MACRO_USER_D).await?;
    let now = Utc::now();
    Ok(repo
        .create_meeting(Meeting {
            id: Uuid::now_v7(),
            share_token: MeetingToken::generate(),
            title: "Weekly review".to_string(),
            scheduled_start: Some(now - TimeDelta::minutes(30)),
            scheduled_end: Some(now + TimeDelta::minutes(30)),
            channel_id: None,
            channel_call_id: None,
            call_id: None,
            user_id: USER_B.to_string(),
        })
        .await?)
}

async fn join(repo: &PgCallRepo, meeting: &Meeting) -> anyhow::Result<MeetingCallAllocation> {
    Ok(repo
        .get_or_create_meeting_call(
            &meeting.id,
            &Uuid::now_v7(),
            CallRecordingSettings::default(),
        )
        .await?)
}

fn segment(
    segment_id: &str,
    speaker: &MacroUserIdStr<'_>,
    at: DateTime<Utc>,
) -> TranscriptSegmentRequest {
    TranscriptSegmentRequest {
        segment_id: segment_id.to_string(),
        speaker_id: speaker.to_string(),
        diarized_speaker_id: None,
        content: segment_id.to_string(),
        started_at: at,
        ended_at: Some(at + TimeDelta::seconds(1)),
        is_final: true,
        stream_started_at: None,
        embedding: None,
    }
}

/// One session from its first join to its archive: the session's room opened
/// at `started_at`, `attendee` joined, said `lines`, and left.
async fn hold_session(
    pool: &Pool<Postgres>,
    repo: &PgCallRepo,
    call: &Call,
    started_at: DateTime<Utc>,
    attendee: &MacroUserIdStr<'_>,
    lines: &[(&str, DateTime<Utc>)],
) -> anyhow::Result<ArchivedCall> {
    move_session_start(pool, call, started_at).await?;
    repo.add_meeting_participant(&call.id, attendee.copied())
        .await
        .map_err(|error| anyhow::anyhow!("{error:?}"))?;
    for (segment_id, at) in lines {
        repo.create_transcript_segment(
            &call.id,
            &call.room_name,
            &segment(segment_id, attendee, *at),
            None,
        )
        .await?;
    }
    repo.remove_participant(&call.id, attendee.copied()).await?;
    repo.archive_call_if_empty(&call.id, &call.room_name)
        .await?
        .ok_or_else(|| anyhow::anyhow!("the empty session was not archived"))
}

/// Moves a live session's start, and the recording part its resume opened
/// with it, to `started_at`.
async fn move_session_start(
    pool: &Pool<Postgres>,
    call: &Call,
    started_at: DateTime<Utc>,
) -> anyhow::Result<()> {
    sqlx::query!(
        "UPDATE call_recording_parts SET started_at = $3 WHERE call_id = $1 AND started_at = $2",
        call.id,
        call.created_at,
        started_at
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "UPDATE calls SET created_at = $2 WHERE id = $1",
        call.id,
        started_at
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// A call's recording parts as `(index, started_at, stopped_at, egress_id)`.
async fn parts_of(
    pool: &Pool<Postgres>,
    call_id: Uuid,
) -> anyhow::Result<Vec<(i16, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>)>> {
    Ok(sqlx::query!(
        "SELECT part_index, started_at, stopped_at, egress_id FROM call_recording_parts WHERE call_id = $1 ORDER BY part_index",
        call_id
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|part| (part.part_index, part.started_at, part.stopped_at, part.egress_id))
    .collect())
}

/// Sets the first session's window to 30 to 20 minutes ago: 10 minutes of talk
/// time, ended inside the meeting's slot.
async fn end_first_session_twenty_minutes_ago(
    pool: &Pool<Postgres>,
    call_id: Uuid,
) -> anyhow::Result<DateTime<Utc>> {
    let started_at = sqlx::query_scalar!(
        "UPDATE call_records SET ended_at = started_at + interval '10 minutes', duration_ms = $2 WHERE id = $1 RETURNING started_at",
        call_id,
        10 * MINUTE_MS,
    )
    .fetch_one(pool)
    .await?;
    Ok(started_at)
}

async fn records_for_meeting(pool: &Pool<Postgres>, meeting_id: Uuid) -> anyhow::Result<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_records WHERE meeting_id = $1"#,
        meeting_id
    )
    .fetch_one(pool)
    .await?)
}

/// The first session, archived and moved to 30 to 20 minutes ago, then a
/// resumed second session that is live.
async fn resumed_meeting(
    pool: &Pool<Postgres>,
    repo: &PgCallRepo,
) -> anyhow::Result<(Meeting, Call, Call)> {
    let now = Utc::now();
    let meeting = scheduled_meeting(pool, repo).await?;
    let MeetingCallAllocation::Started(first) = join(repo, &meeting).await? else {
        anyhow::bail!("the first join must start the call");
    };
    hold_session(
        pool,
        repo,
        &first,
        now - TimeDelta::minutes(30),
        USER_C.deref(),
        &[
            ("first-a", now - TimeDelta::minutes(29)),
            ("first-b", now - TimeDelta::minutes(25)),
        ],
    )
    .await?;
    end_first_session_twenty_minutes_ago(pool, first.id).await?;
    let MeetingCallAllocation::Resumed(second) = join(repo, &meeting).await? else {
        anyhow::bail!("a rejoin inside the slot must resume the call");
    };
    Ok((meeting, first, second))
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_rejoined_scheduled_meeting_is_one_record_with_two_sessions(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let now = Utc::now();
    let (meeting, first, second) = resumed_meeting(&pool, &repo).await?;
    assert_eq!(second.id, first.id);
    assert_ne!(second.room_name, first.room_name);

    let merged = hold_session(
        &pool,
        &repo,
        &second,
        now - TimeDelta::minutes(5),
        USER_D.deref(),
        &[
            ("second-a", now - TimeDelta::minutes(4)),
            ("second-b", now - TimeDelta::minutes(2)),
        ],
    )
    .await?;

    assert_eq!(records_for_meeting(&pool, meeting.id).await?, 1);
    let record = sqlx::query!(
        "SELECT started_at, ended_at, duration_ms FROM call_records WHERE id = $1",
        first.id
    )
    .fetch_one(&pool)
    .await?;
    let sessions = sqlx::query!(
        "SELECT room_name, started_at, ended_at FROM call_record_sessions WHERE call_record_id = $1",
        first.id
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(sessions.len(), 1);
    let session = &sessions[0];
    assert_eq!(session.room_name, second.room_name);
    // The record still starts at the first session; talk time is the sum of
    // both sessions, not the span with the gap between them.
    assert_eq!(merged.started_at, record.started_at);
    assert_eq!(record.ended_at, session.ended_at);
    assert_eq!(
        record.duration_ms,
        10 * MINUTE_MS + (session.ended_at - session.started_at).num_milliseconds()
    );
    assert_eq!(merged.duration_ms, record.duration_ms);
    let mut participants = merged.participants.clone();
    participants.sort();
    assert_eq!(participants, vec![USER_C.to_string(), USER_D.to_string()]);

    // Both sessions' lines, numbered in the order they were said.
    let transcript = sqlx::query!(
        "SELECT segment_id, sequence_num, started_at FROM call_record_transcripts WHERE call_record_id = $1 ORDER BY sequence_num",
        first.id
    )
    .fetch_all(&pool)
    .await?;
    let segments: Vec<_> = transcript
        .iter()
        .map(|line| line.segment_id.as_deref())
        .collect();
    assert_eq!(
        segments,
        vec![
            Some("first-a"),
            Some("first-b"),
            Some("second-a"),
            Some("second-b")
        ]
    );
    assert!(
        transcript
            .windows(2)
            .all(|pair| pair[0].sequence_num < pair[1].sequence_num
                && pair[0].started_at < pair[1].started_at)
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn someone_in_both_sessions_is_one_participant(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    let before = sqlx::query!(
        "SELECT joined_at, left_at FROM call_record_participants WHERE call_record_id = $1 AND user_id = $2",
        first.id,
        USER_C.as_ref()
    )
    .fetch_one(&pool)
    .await?;

    hold_session(
        &pool,
        &repo,
        &second,
        Utc::now() - TimeDelta::minutes(5),
        USER_C.deref(),
        &[],
    )
    .await?;

    let after = sqlx::query!(
        "SELECT joined_at, left_at FROM call_record_participants WHERE call_record_id = $1 AND user_id = $2",
        first.id,
        USER_C.as_ref()
    )
    .fetch_all(&pool)
    .await?;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].joined_at, before.joined_at);
    assert!(after[0].left_at > before.left_at);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_join_after_the_scheduled_end_starts_a_new_call(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let meeting = scheduled_meeting(&pool, &repo).await?;
    let first = join(&repo, &meeting).await?.call().clone();
    hold_session(&pool, &repo, &first, Utc::now(), USER_C.deref(), &[]).await?;
    sqlx::query!(
        "UPDATE call_meetings SET scheduled_start = now() - interval '2 hours', scheduled_end = now() - interval '1 hour' WHERE id = $1",
        meeting.id
    )
    .execute(&pool)
    .await?;

    let MeetingCallAllocation::Started(next) = join(&repo, &meeting).await? else {
        panic!("a join after the end must start a new call");
    };
    assert_ne!(next.id, first.id);
    hold_session(&pool, &repo, &next, Utc::now(), USER_C.deref(), &[]).await?;
    assert_eq!(records_for_meeting(&pool, meeting.id).await?, 2);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_call_that_ended_before_the_slot_opened_is_not_resumed(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let meeting = scheduled_meeting(&pool, &repo).await?;
    let first = join(&repo, &meeting).await?.call().clone();
    hold_session(&pool, &repo, &first, Utc::now(), USER_C.deref(), &[]).await?;
    // A link test 20 minutes before the slot's early-join window.
    sqlx::query!(
        "UPDATE call_records SET started_at = now() - interval '70 minutes', ended_at = now() - interval '65 minutes', duration_ms = $2 WHERE id = $1",
        first.id,
        5 * MINUTE_MS,
    )
    .execute(&pool)
    .await?;

    let MeetingCallAllocation::Started(next) = join(&repo, &meeting).await? else {
        panic!("a call from before the slot must not be resumed");
    };
    assert_ne!(next.id, first.id);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn instant_meetings_never_resume(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());

    let scheduled = scheduled_meeting(&pool, &repo).await?;
    let mut instant = scheduled.clone();
    instant.id = Uuid::now_v7();
    instant.share_token = MeetingToken::generate();
    instant.scheduled_start = None;
    instant.scheduled_end = None;
    let instant = repo.create_meeting(instant).await?;
    let first = join(&repo, &instant).await?.call().clone();
    hold_session(&pool, &repo, &first, Utc::now(), USER_D.deref(), &[]).await?;
    let again = join(&repo, &instant).await?;
    assert!(matches!(&again, MeetingCallAllocation::Started(call) if call.id != first.id));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn two_rejoins_at_once_resume_one_session(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let meeting = scheduled_meeting(&pool, &repo).await?;
    let first = join(&repo, &meeting).await?.call().clone();
    hold_session(&pool, &repo, &first, Utc::now(), USER_C.deref(), &[]).await?;

    let (one, two) = tokio::join!(join(&repo, &meeting), join(&repo, &meeting));
    let (one, two) = (one?, two?);
    let mut outcomes = [one.kind(), two.kind()];
    outcomes.sort_unstable();
    assert_eq!(outcomes, ["joined", "resumed"]);
    assert_eq!(one.call().id, first.id);
    assert_eq!(two.call().id, first.id);
    let live = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM calls WHERE id = $1"#,
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(live, 1);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn archiving_an_earlier_session_leaves_the_resumed_one_alone(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;

    // A caller still holding the first session's call.
    let stale = repo
        .archive_call_if_empty(&first.id, &first.room_name)
        .await;
    assert!(matches!(stale, Err(CallError::NotFound(_))));
    let stale = repo.archive_call(&first.id, &first.room_name).await;
    assert!(matches!(stale, Err(CallError::NotFound(_))));

    let live = repo.get_call_by_id(&first.id).await?;
    assert_eq!(live.map(|call| call.room_name), Some(second.room_name));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn late_recording_writers_find_their_own_session(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    let call_id = first.id;
    let now = Utc::now();
    move_session_start(&pool, &second, now - TimeDelta::minutes(5)).await?;

    // The first session's recorder attaching after the resume never lands on
    // the live session; the earlier recording is part 0 by now, so it is
    // refused and its caller stops it.
    assert!(
        !repo
            .attach_meeting_recording(&call_id, &first.room_name, "first-egress")
            .await?
    );
    assert_eq!(
        repo.get_call_by_id(&call_id)
            .await?
            .and_then(|call| call.egress_id),
        None
    );

    // The live session's recorder attaches to the part its resume opened,
    // then its session ends.
    assert!(
        repo.attach_meeting_recording(&call_id, &second.room_name, "second-egress")
            .await?
    );
    repo.archive_call(&call_id, &second.room_name).await?;
    // Its file and start reach the part, not the record's own (first) recording.
    assert_eq!(
        repo.set_recording_key_by_egress_id("second-egress", "second.mp4")
            .await?,
        None
    );
    let file = repo
        .set_recording_part_key("second-egress", "second.mp4")
        .await?
        .ok_or_else(|| anyhow::anyhow!("the part has the recorder"))?;
    assert_eq!(file.call_id, call_id);
    assert!(file.archived);
    let second_started = now - TimeDelta::minutes(4);
    assert!(
        repo.set_recording_started_at_by_egress_id("second-egress", second_started)
            .await?
    );

    // The agent's first audio frame is a better anchor than the webhook's; a
    // line for an ended session sets it but is not appended.
    let first_audio = second_started - TimeDelta::seconds(2);
    let mut late_line = segment("late", USER_D.deref(), Utc::now());
    late_line.stream_started_at = Some(first_audio);
    repo.create_transcript_segment(&call_id, &second.room_name, &late_line, None)
        .await?;

    let record = sqlx::query!(
        "SELECT egress_id, recording_key FROM call_records WHERE id = $1",
        call_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(record.egress_id, None);
    assert_eq!(record.recording_key, None);
    let part = sqlx::query!(
        r#"SELECT egress_id, recording_key, recording_started_at AS "recording_started_at: DateTime<Utc>" FROM call_recording_parts WHERE call_id = $1 AND part_index = 1"#,
        call_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(part.egress_id.as_deref(), Some("second-egress"));
    assert_eq!(part.recording_key.as_deref(), Some("second.mp4"));
    assert_eq!(
        part.recording_started_at.map(|at| at.timestamp_micros()),
        Some(first_audio.timestamp_micros())
    );
    let late_lines = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_record_transcripts WHERE call_record_id = $1 AND segment_id = 'late'"#,
        call_id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(late_lines, 0);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn rooms_of_ended_sessions_belong_to_their_call(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;

    assert_eq!(
        repo.get_ended_session_call(&first.room_name).await?,
        Some(first.id)
    );
    // The live session's room is not left over.
    assert_eq!(repo.get_ended_session_call(&second.room_name).await?, None);
    assert_eq!(repo.get_ended_session_call("unknown-room").await?, None);

    repo.archive_call(&second.id, &second.room_name).await?;
    assert_eq!(
        repo.get_ended_session_call(&second.room_name).await?,
        Some(first.id)
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_resumed_call_reads_as_live_then_as_one_call_of_two_parts(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    let page = CallRecordPage {
        by_start: true,
        after: None,
    };

    // While live again the live session wins every read, and the first
    // session's attendee still counts as having attended.
    let live = repo
        .get_call_record_by_call_id(&first.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("record"))?;
    assert!(live.is_active);
    assert_eq!(live.room_name.as_deref(), Some(second.room_name.as_str()));
    let live_parts: Vec<_> = live
        .recording_parts
        .iter()
        .map(|part| (part.index, part.stopped_at.is_some()))
        .collect();
    assert_eq!(live_parts, vec![(0, true), (1, false)]);
    let listed = repo
        .get_call_records_by_user(USER_C.deref().copied(), 10, &None, page)
        .await?;
    let listed: Vec<_> = listed
        .iter()
        .filter(|record| record.call_id == first.id)
        .collect();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].is_active);
    assert_eq!(listed[0].status, Some(CallStatus::Attended));
    // It keeps the call's first start, so it doesn't move while live again.
    let first_start = sqlx::query_scalar!(
        "SELECT started_at FROM call_records WHERE id = $1",
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(listed[0].started_at, first_start);

    repo.archive_call(&second.id, &second.room_name).await?;
    let record = repo
        .get_call_record_by_call_id(&first.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("record"))?;
    assert!(!record.is_active);
    let windows: Vec<_> = record
        .recording_parts
        .iter()
        .map(|part| (part.started_at, part.stopped_at))
        .collect();
    let session = sqlx::query!(
        "SELECT started_at, ended_at FROM call_record_sessions WHERE room_name = $1",
        second.room_name
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(
        windows,
        vec![
            (
                record.started_at,
                Some(record.started_at + TimeDelta::minutes(10))
            ),
            (session.started_at, Some(session.ended_at)),
        ]
    );
    let listed = repo
        .get_call_records_by_user(USER_C.deref().copied(), 10, &None, page)
        .await?;
    assert_eq!(
        listed
            .iter()
            .filter(|record| record.call_id == first.id && !record.is_active)
            .count(),
        1
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn deleting_a_resumed_call_waits_for_it_to_end_then_removes_every_part(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    assert!(
        repo.attach_meeting_recording(&first.id, &second.room_name, "second-egress")
            .await?
    );
    sqlx::query!(
        "UPDATE call_records SET recording_key = 'first.mp4', preview_url = 'first.jpg' WHERE id = $1",
        first.id
    )
    .execute(&pool)
    .await?;

    assert!(matches!(
        repo.delete_call_record(&first.id).await,
        Err(CallError::Conflict(_))
    ));

    repo.archive_call(&second.id, &second.room_name).await?;
    repo.set_recording_part_key("second-egress", "second.mp4")
        .await?;
    let deleted = repo
        .delete_call_record(&first.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("the record was deleted"))?;
    assert_eq!(
        deleted,
        DeletedCallRecordStorageKeys {
            recording_key: Some("first.mp4".to_string()),
            part_recording_keys: vec!["second.mp4".to_string()],
            preview_key: Some("first.jpg".to_string()),
        }
    );
    assert!(parts_of(&pool, first.id).await?.is_empty());
    let sessions = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_record_sessions WHERE call_record_id = $1"#,
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(sessions, 0);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_summary_of_earlier_sessions_is_not_written_after_a_merge(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    let first_session_end =
        sqlx::query_scalar!("SELECT ended_at FROM call_records WHERE id = $1", first.id)
            .fetch_one(&pool)
            .await?;

    repo.archive_call(&second.id, &second.room_name).await?;

    // A summary task that read the record before the merge.
    assert!(
        !repo
            .insert_call_summary(&first.id, first_session_end, "Only the first session.")
            .await?
    );
    let merged_end =
        sqlx::query_scalar!("SELECT ended_at FROM call_records WHERE id = $1", first.id)
            .fetch_one(&pool)
            .await?;
    assert!(
        repo.insert_call_summary(&first.id, merged_end, "The whole call.")
            .await?
    );
    let summary = sqlx::query_scalar!("SELECT summary FROM call_records WHERE id = $1", first.id)
        .fetch_one(&pool)
        .await?;
    assert_eq!(summary.as_deref(), Some("The whole call."));
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_resumed_session_records_into_its_own_part_and_stops_like_any_part(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    let record_end =
        sqlx::query_scalar!("SELECT ended_at FROM call_records WHERE id = $1", first.id)
            .fetch_one(&pool)
            .await?;

    // The earlier recording is part 0, the live session's opens part 1 at
    // the session's start.
    let parts = parts_of(&pool, first.id).await?;
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].2, Some(record_end));
    assert_eq!(
        (parts[1].0, parts[1].1, parts[1].2),
        (1, second.created_at, None)
    );
    let recording = repo
        .get_call_recording(&first.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("live call"))?;
    assert!(recording.is_recording());

    // The owner stops and resumes the live session's recording.
    assert!(
        repo.attach_meeting_recording(&first.id, &second.room_name, "second-egress")
            .await?
    );
    let stopped = repo
        .mark_recording_stopped(&first.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("live call"))?;
    assert_eq!(stopped.egress_id.as_deref(), Some("second-egress"));
    repo.resume_recording(&first.id).await?;
    let indexes: Vec<_> = parts_of(&pool, first.id)
        .await?
        .into_iter()
        .map(|part| (part.0, part.2.is_some()))
        .collect();
    assert_eq!(indexes, vec![(0, true), (1, true), (2, false)]);

    // Archival closes the open part, and the record keeps recording on.
    repo.archive_call(&second.id, &second.room_name).await?;
    assert!(
        parts_of(&pool, first.id)
            .await?
            .iter()
            .all(|part| part.2.is_some())
    );
    let stopped_at = sqlx::query_scalar!(
        "SELECT recording_stopped_at FROM call_records WHERE id = $1",
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(stopped_at, None);
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_resumed_session_keeps_the_calls_recording_choices(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let meeting = scheduled_meeting(&pool, &repo).await?;
    let first = join(&repo, &meeting).await?.call().clone();
    hold_session(&pool, &repo, &first, Utc::now(), USER_C.deref(), &[]).await?;

    // The owner turned recording off before the call started, and on since:
    // the call stays unrecorded.
    sqlx::query!(
        "UPDATE call_records SET recording_enabled = false WHERE id = $1",
        first.id
    )
    .execute(&pool)
    .await?;
    let MeetingCallAllocation::Resumed(second) = join(&repo, &meeting).await? else {
        anyhow::bail!("a rejoin inside the slot must resume the call");
    };
    let recording = repo
        .get_call_recording(&second.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("live call"))?;
    assert!(!recording.settings.recording_enabled);
    assert!(parts_of(&pool, first.id).await?.is_empty());
    hold_session(&pool, &repo, &second, Utc::now(), USER_C.deref(), &[]).await?;

    // A stop the owner never undid holds in the next session: no part opens.
    let stopped_at = Utc::now() - TimeDelta::seconds(30);
    sqlx::query!(
        "UPDATE call_records SET recording_enabled = true, recording_stopped_at = $2 WHERE id = $1",
        first.id,
        stopped_at
    )
    .execute(&pool)
    .await?;
    let MeetingCallAllocation::Resumed(third) = join(&repo, &meeting).await? else {
        anyhow::bail!("a rejoin inside the slot must resume the call");
    };
    let recording = repo
        .get_call_recording(&third.id)
        .await?
        .ok_or_else(|| anyhow::anyhow!("live call"))?;
    assert!(recording.is_stopped());
    let parts = parts_of(&pool, first.id).await?;
    assert_eq!(parts.len(), 1);
    assert!(parts[0].2.is_some());
    // Nor does the session's recorder attach.
    assert!(
        !repo
            .attach_meeting_recording(&third.id, &third.room_name, "third-egress")
            .await?
    );
    Ok(())
}

#[sqlx::test(
    fixtures(path = "../../../../fixtures", scripts("call_repo")),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_discard_in_a_resumed_session_keeps_the_earlier_sessions_recording(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = repo(pool.clone());
    let (_, first, second) = resumed_meeting(&pool, &repo).await?;
    // The first session's recording, on its record and on part 0.
    sqlx::query!(
        "UPDATE call_records SET recording_key = 'first.mp4', preview_url = 'first.jpg' WHERE id = $1",
        first.id
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        "UPDATE call_recording_parts SET recording_key = 'first.mp4', preview_key = 'first.jpg' WHERE call_id = $1 AND part_index = 0",
        first.id
    )
    .execute(&pool)
    .await?;
    let first_transcript = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_record_transcripts WHERE call_record_id = $1"#,
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert!(first_transcript > 0);
    assert!(
        repo.attach_meeting_recording(&first.id, &second.room_name, "second-egress")
            .await?
    );
    repo.set_recording_part_key("second-egress", "second.mp4")
        .await?
        .ok_or_else(|| anyhow::anyhow!("part 1"))?;

    let discarded = repo
        .discard_recording(&first.id, USER_B.as_ref())
        .await?
        .ok_or_else(|| anyhow::anyhow!("live call"))?;

    // Only the live session's part is discarded, and only its file deleted.
    assert_eq!(discarded.parts, 1);
    assert_eq!(
        discarded.files,
        vec![DiscardedPartFiles {
            call_id: first.id,
            part_index: 1,
            recording_key: Some("second.mp4".to_string()),
            preview_key: None,
        }]
    );
    let part_0 = sqlx::query!(
        "SELECT discarded_at, recording_key, preview_key FROM call_recording_parts WHERE call_id = $1 AND part_index = 0",
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(part_0.discarded_at, None);
    assert_eq!(part_0.recording_key.as_deref(), Some("first.mp4"));
    assert_eq!(part_0.preview_key.as_deref(), Some("first.jpg"));
    let record = sqlx::query!(
        "SELECT recording_key, preview_url FROM call_records WHERE id = $1",
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(record.recording_key.as_deref(), Some("first.mp4"));
    assert_eq!(record.preview_url.as_deref(), Some("first.jpg"));
    let transcript_after = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "count!" FROM call_record_transcripts WHERE call_record_id = $1"#,
        first.id
    )
    .fetch_one(&pool)
    .await?;
    assert_eq!(transcript_after, first_transcript);
    let kept: Vec<_> = super::super::recording::read_recording_parts(&pool, &first.id)
        .await?
        .into_iter()
        .map(|part| part.index)
        .collect();
    assert_eq!(kept, vec![0], "the earlier session's part still plays");
    Ok(())
}
