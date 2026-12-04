//! Postgres-backed repository for call state.

mod call_list;
mod edit;
mod imported;
mod lifecycle;
mod meetings;
mod preparations;
mod property_clauses;
mod recording;
mod team_share;

#[cfg(test)]
mod test;

use std::collections::{HashMap, HashSet};

use channels::outbound::channel_name::{
    batch_resolve_channel_names, resolve_channel_name_for_viewers,
};
use chrono::{DateTime, SubsecRound, Utc};
use entity_access::domain::models::AccessLevel;
use filter_ast::Expr;
use item_filters::{
    CallStatus,
    ast::{LiteralTree, call::CallLiteral},
};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use models_permissions::share_permission::team_share::TeamShareFacts;
use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::meetings::{
    GuestId, Meeting, MeetingCallAllocation, MeetingPreparation, MeetingToken, UpdateMeetingRequest,
};
use crate::domain::models::{
    ActiveCallSummary, AddParticipantError, ArchivedCall, Call, CallError, CallParticipant,
    CallPeople, CallRecord, CallRecordGuest, CallRecordPage, CallRecordParticipant,
    CallRecordPreview, CallRecordPreviewData, CallRecordTranscriptSegment, CallRecordingPart,
    CallRecordingSettings, CallRecordingState, CustomSpeakerAssignment,
    DeletedCallRecordStorageKeys, DiscardedCallRecording, DiscardedPartFiles,
    EditCallRecordRepoArgs, EnrichedCallTranscript, RecordingPartFile, RecordingPartStarted,
    RecordingPeriod, ResumedCallRecording, StoppedCallRecording, TranscriptSegmentRequest,
    WithCallId,
};
use crate::domain::ports::CallRepository;

/// Name of the partial unique index enforcing one active call per user.
const ACTIVE_CALL_UNIQUE_INDEX: &str = "call_participants_one_active_per_user";

/// Translate a sqlx error from an `add_participant` insert into the domain
/// [`AddParticipantError`]. A unique-violation on the
/// `call_participants_one_active_per_user` partial index becomes
/// [`AddParticipantError::UserAlreadyActive`]; everything else is wrapped.
fn classify_add_participant_err(err: sqlx::Error) -> AddParticipantError {
    if err.as_database_error().and_then(|db| db.constraint()) == Some(ACTIVE_CALL_UNIQUE_INDEX) {
        AddParticipantError::UserAlreadyActive
    } else {
        AddParticipantError::Repository(err.into())
    }
}

/// Extract channel_id UUIDs from a call filter AST.
fn extract_channel_ids(filter: &LiteralTree<CallLiteral>) -> Vec<Uuid> {
    let Some(expr) = filter else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    collect_channel_ids(expr, &mut ids);
    ids
}

fn collect_channel_ids(expr: &Expr<CallLiteral>, ids: &mut Vec<Uuid>) {
    match expr {
        Expr::Literal(CallLiteral::ChannelId(id)) => ids.push(*id),
        Expr::Literal(CallLiteral::CallId(_)) => {}
        Expr::Literal(CallLiteral::Status(_)) => {}
        Expr::Literal(CallLiteral::Attended(_)) => {}
        // Speaker is transcript-segment-only; soup's call list ignores it.
        Expr::Literal(CallLiteral::Speaker(_)) => {}
        // Tag/property conditions are handled by `property_clauses`.
        Expr::Literal(CallLiteral::Property(_)) => {}
        Expr::And(a, b) | Expr::Or(a, b) => {
            collect_channel_ids(a, ids);
            collect_channel_ids(b, ids);
        }
        Expr::Not(inner) => collect_channel_ids(inner, ids),
    }
}

/// Extract call_id UUIDs from a call filter AST.
fn extract_call_ids(filter: &LiteralTree<CallLiteral>) -> Vec<Uuid> {
    let Some(expr) = filter else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    collect_call_ids(expr, &mut ids);
    ids
}

fn collect_call_ids(expr: &Expr<CallLiteral>, ids: &mut Vec<Uuid>) {
    match expr {
        Expr::Literal(CallLiteral::CallId(id)) => ids.push(*id),
        Expr::Literal(CallLiteral::ChannelId(_)) => {}
        Expr::Literal(CallLiteral::Status(_)) => {}
        Expr::Literal(CallLiteral::Attended(_)) => {}
        Expr::Literal(CallLiteral::Speaker(_)) => {}
        Expr::Literal(CallLiteral::Property(_)) => {}
        Expr::And(a, b) | Expr::Or(a, b) => {
            collect_call_ids(a, ids);
            collect_call_ids(b, ids);
        }
        Expr::Not(inner) => collect_call_ids(inner, ids),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CallStatusSet {
    attended: bool,
    missed: bool,
    unattended: bool,
}

impl CallStatusSet {
    fn one(status: CallStatus) -> Self {
        match status {
            CallStatus::Attended => Self {
                attended: true,
                missed: false,
                unattended: false,
            },
            CallStatus::Missed => Self {
                attended: false,
                missed: true,
                unattended: false,
            },
            CallStatus::Unattended => Self {
                attended: false,
                missed: false,
                unattended: true,
            },
        }
    }

    fn not_participant() -> Self {
        Self {
            attended: false,
            missed: true,
            unattended: true,
        }
    }

    fn is_all(self) -> bool {
        self.attended && self.missed && self.unattended
    }

    fn complement(self) -> Self {
        Self {
            attended: !self.attended,
            missed: !self.missed,
            unattended: !self.unattended,
        }
    }

    fn intersect(self, other: Self) -> Self {
        Self {
            attended: self.attended && other.attended,
            missed: self.missed && other.missed,
            unattended: self.unattended && other.unattended,
        }
    }

    fn union(self, other: Self) -> Self {
        Self {
            attended: self.attended || other.attended,
            missed: self.missed || other.missed,
            unattended: self.unattended || other.unattended,
        }
    }

    fn values(self) -> Vec<CallStatus> {
        let mut statuses = Vec::new();
        if self.attended {
            statuses.push(CallStatus::Attended);
        }
        if self.missed {
            statuses.push(CallStatus::Missed);
        }
        if self.unattended {
            statuses.push(CallStatus::Unattended);
        }
        statuses
    }
}

fn call_status_sql_value(status: CallStatus) -> &'static str {
    match status {
        CallStatus::Attended => "ATTENDED",
        CallStatus::Missed => "MISSED",
        CallStatus::Unattended => "UNATTENDED",
    }
}

fn call_status_from_sql(value: &str) -> CallStatus {
    match value {
        "ATTENDED" => CallStatus::Attended,
        "MISSED" => CallStatus::Missed,
        "UNATTENDED" => CallStatus::Unattended,
        _ => unreachable!("call status query returned an unsupported status"),
    }
}

/// Extract viewer-relative status constraints from a call filter AST.
///
/// Legacy `Attended(false)` means the viewer is not a participant, which now
/// includes both missed and unattended calls.
fn extract_status_filter(filter: &LiteralTree<CallLiteral>) -> Option<Vec<CallStatus>> {
    let expr = filter.as_ref()?;
    let status_set = status_set_for_expr(expr)?;
    (!status_set.is_all()).then(|| status_set.values())
}

fn status_set_for_expr(expr: &Expr<CallLiteral>) -> Option<CallStatusSet> {
    match expr {
        Expr::Literal(CallLiteral::Status(status)) => Some(CallStatusSet::one(*status)),
        Expr::Literal(CallLiteral::Attended(true)) => {
            Some(CallStatusSet::one(CallStatus::Attended))
        }
        Expr::Literal(CallLiteral::Attended(false)) => Some(CallStatusSet::not_participant()),
        Expr::Literal(CallLiteral::CallId(_))
        | Expr::Literal(CallLiteral::ChannelId(_))
        | Expr::Literal(CallLiteral::Speaker(_))
        | Expr::Literal(CallLiteral::Property(_)) => None,
        Expr::And(a, b) => match (status_set_for_expr(a), status_set_for_expr(b)) {
            (Some(left), Some(right)) => Some(left.intersect(right)),
            (Some(status_set), None) | (None, Some(status_set)) => Some(status_set),
            (None, None) => None,
        },
        Expr::Or(a, b) => match (status_set_for_expr(a), status_set_for_expr(b)) {
            (Some(left), Some(right)) => Some(left.union(right)),
            _ => None,
        },
        Expr::Not(inner) => status_set_for_expr(inner).map(CallStatusSet::complement),
    }
}

/// Postgres implementation of [`CallRepository`].
#[derive(Clone)]
pub struct PgCallRepo {
    pool: PgPool,
}

impl PgCallRepo {
    /// Create a new repo with the given connection pool.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl CallRepository for PgCallRepo {
    type Err = sqlx::Error;

    async fn can_join_call(&self, call_id: &Uuid, user_id: &str) -> Result<bool, Self::Err> {
        sqlx::query_scalar!(
            r#"SELECT (
                EXISTS (
                    SELECT 1 FROM calls c
                    JOIN comms_channel_participants p ON p.channel_id = c.channel_id
                    WHERE c.id = $1 AND p.user_id = $2 AND p.left_at IS NULL
                ) OR EXISTS (
                    SELECT 1 FROM calls c
                    JOIN call_meetings m ON m.id = c.meeting_id
                    WHERE c.id = $1 AND c.channel_id IS NULL AND m.cancelled_at IS NULL
                      AND (m.user_id = $2 OR EXISTS (
                          SELECT 1 FROM call_participants p
                          WHERE p.call_id = c.id AND p.user_id = $2
                      ) OR EXISTS (
                          SELECT 1 FROM call_invitees i
                          WHERE i.call_id = c.id AND i.user_id = $2
                      ))
                )
            ) AS "allowed!""#,
            call_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    async fn list_joinable_calls(&self, user_id: &str) -> Result<Vec<Call>, Self::Err> {
        sqlx::query_as!(
            Call,
            r#"
            SELECT c.id, c.channel_id, c.room_name, c.created_by, c.created_at, c.egress_id
            FROM calls c
            WHERE EXISTS (
                SELECT 1 FROM comms_channel_participants p
                WHERE p.channel_id = c.channel_id AND p.user_id = $1 AND p.left_at IS NULL
            ) OR (c.channel_id IS NULL AND EXISTS (
                SELECT 1 FROM call_meetings m
                WHERE m.id = c.meeting_id AND m.cancelled_at IS NULL
                  AND (m.user_id = $1 OR EXISTS (
                      SELECT 1 FROM call_participants p WHERE p.call_id = c.id AND p.user_id = $1
                  ) OR EXISTS (
                      SELECT 1 FROM call_invitees i WHERE i.call_id = c.id AND i.user_id = $1
                  ))
            ))
            ORDER BY c.created_at DESC
        "#,
            user_id
        )
        .fetch_all(&self.pool)
        .await
    }

    async fn is_agent_account(&self, user_id: &str) -> Result<bool, Self::Err> {
        Ok(
            sqlx::query_scalar!(r#"SELECT "isAgent" FROM "User" WHERE id = $1"#, user_id)
                .fetch_optional(&self.pool)
                .await?
                .unwrap_or(false),
        )
    }

    async fn set_participant_client(
        &self,
        call_id: &Uuid,
        user_id: &str,
        client: &str,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            "UPDATE call_participants SET client = $3 WHERE call_id = $1 AND user_id = $2 AND left_at IS NULL",
            call_id, user_id, client,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn archive_call_if_program_only(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> Result<Option<ArchivedCall>, CallError> {
        self.archive_session(
            call_id,
            room_name,
            false,
            Some(Utc::now() - chrono::TimeDelta::seconds(60)),
        )
        .await
    }

    async fn insert_meeting_preparation(
        &self,
        actor: &str,
        preparation: &MeetingPreparation,
    ) -> Result<(), CallError> {
        self.persist_preparation(actor, preparation).await
    }
    async fn claim_meeting_preparation(
        &self,
        id: &Uuid,
        actor: &str,
        meeting_id: &Uuid,
    ) -> Result<(), CallError> {
        self.claim_preparation(id, actor, meeting_id).await
    }
    async fn cancel_meeting_preparation(&self, id: &Uuid, actor: &str) -> Result<bool, CallError> {
        self.discard_preparation(id, actor).await
    }
    async fn get_meeting_preparation(
        &self,
        meeting_id: &Uuid,
    ) -> Result<Option<MeetingPreparation>, CallError> {
        self.fetch_preparation(meeting_id).await
    }

    async fn create_meeting(&self, meeting: Meeting) -> Result<Meeting, CallError> {
        self.persist_meeting(meeting).await
    }
    async fn get_meeting_for_call(
        &self,
        call_id: &Uuid,
        include_cancelled: bool,
    ) -> Result<Option<Meeting>, CallError> {
        self.fetch_meeting_for_call(call_id, include_cancelled)
            .await
    }
    async fn get_meeting(&self, token: &MeetingToken) -> Result<Option<Meeting>, CallError> {
        self.fetch_meeting(token).await
    }
    async fn list_meetings(&self, user_id: &str) -> Result<Vec<Meeting>, CallError> {
        self.fetch_meetings(user_id).await
    }
    async fn list_active_meetings(&self, user_id: &str) -> Result<Vec<Meeting>, CallError> {
        self.fetch_active_meetings(user_id).await
    }
    async fn add_meeting_invitees<'a>(
        &self,
        meeting_id: &Uuid,
        call_id: &Uuid,
        users: &[MacroUserIdStr<'a>],
    ) -> Result<(), CallError> {
        self.persist_meeting_invitees(meeting_id, call_id, users)
            .await
    }
    async fn update_meeting(
        &self,
        meeting_id: &Uuid,
        user_id: &str,
        request: UpdateMeetingRequest,
    ) -> Result<Option<Meeting>, CallError> {
        self.update_owned_meeting(meeting_id, user_id, request)
            .await
    }
    async fn cancel_meeting(&self, meeting_id: &Uuid, user_id: &str) -> Result<bool, CallError> {
        self.cancel_owned_meeting(meeting_id, user_id).await
    }
    async fn get_or_create_meeting_call(
        &self,
        meeting_id: &Uuid,
        candidate_call_id: &Uuid,
        recording: CallRecordingSettings,
    ) -> Result<MeetingCallAllocation, CallError> {
        self.allocate_meeting_call(meeting_id, candidate_call_id, recording)
            .await
    }
    async fn get_recording_settings(
        &self,
        user_id: &str,
    ) -> Result<CallRecordingSettings, Self::Err> {
        self.read_recording_settings(user_id).await
    }
    async fn set_recording_settings(
        &self,
        user_id: &str,
        settings: CallRecordingSettings,
    ) -> Result<(), Self::Err> {
        self.write_recording_settings(user_id, settings).await
    }
    async fn get_call_recording(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallRecordingState>, Self::Err> {
        self.read_call_recording(call_id).await
    }
    async fn mark_recording_stopped(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<StoppedCallRecording>, Self::Err> {
        self.write_recording_stopped(call_id).await
    }
    async fn discard_recording(
        &self,
        call_id: &Uuid,
        actor: &str,
    ) -> Result<Option<DiscardedCallRecording>, Self::Err> {
        self.write_recording_discarded(call_id, actor).await
    }
    async fn list_discarded_files(&self, limit: i64) -> Result<Vec<DiscardedPartFiles>, Self::Err> {
        self.read_discarded_files(limit).await
    }
    async fn mark_discarded_files_deleted(
        &self,
        files: &DiscardedPartFiles,
    ) -> Result<bool, Self::Err> {
        self.write_discarded_files_deleted(files).await
    }
    async fn resume_recording(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<ResumedCallRecording>, Self::Err> {
        self.write_recording_resumed(call_id).await
    }
    async fn attach_recording_part(
        &self,
        call_id: &Uuid,
        part_index: i16,
        egress_id: &str,
    ) -> Result<bool, Self::Err> {
        self.write_recording_part_egress(call_id, part_index, egress_id)
            .await
    }
    async fn claim_recording_change(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<DateTime<Utc>>, Self::Err> {
        PgCallRepo::claim_recording_change(self, call_id).await
    }
    async fn release_recording_change(
        &self,
        call_id: &Uuid,
        until: DateTime<Utc>,
    ) -> Result<(), Self::Err> {
        PgCallRepo::release_recording_change(self, call_id, until).await
    }
    async fn set_recording_part_key(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> Result<Option<RecordingPartFile>, Self::Err> {
        self.write_recording_part_key(egress_id, recording_key)
            .await
    }
    async fn add_guest(
        &self,
        call_id: &Uuid,
        guest_id: GuestId,
        name: &str,
    ) -> Result<(), CallError> {
        self.persist_guest(call_id, guest_id, name).await
    }
    async fn reconcile_guest(
        &self,
        call_id: &Uuid,
        guest_id: GuestId,
        joined: bool,
    ) -> Result<(), CallError> {
        self.update_guest(call_id, guest_id, joined).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn create_call(
        &self,
        call_id: &Uuid,
        channel_id: &Uuid,
        room_name: &str,
        created_by: MacroUserIdStr<'_>,
        channel_thread: bool,
        recording: CallRecordingSettings,
    ) -> Result<Option<Call>, CallError> {
        let mut tx = self.pool.begin().await?;

        // Create the share permission. Call access is channel-based by design,
        // so the team default link-share preference intentionally does not
        // apply: link sharing is off and the channel gets an explicit edit grant.
        let share_permission_id = uuid::Uuid::now_v7().to_string();
        sqlx::query!(
            r#"
            INSERT INTO "SharePermission" (
                "id",
                "linkShare",
                "linkShareAccessLevel",
                "createdAt",
                "updatedAt"
            )
            VALUES ($1, NULL, NULL, NOW(), NOW())
            "#,
            share_permission_id,
        )
        .execute(tx.as_mut())
        .await?;

        // insert channel share permission
        sqlx::query!(
            r#"
            INSERT INTO "ChannelSharePermission" ("share_permission_id", "channel_id", "access_level")
            VALUES ($1, $2, $3)
            "#,
            share_permission_id,
            &channel_id.to_string(),
            AccessLevel::Edit as _,
        )
        .execute(tx.as_mut())
        .await?;

        // owner entity access row
        entity_access_db_utils::insert_entity_access_row(
            &mut tx,
            call_id,
            entity_access_db_utils::EntityType::Call,
            created_by.as_ref(),
            entity_access_db_utils::EntityAccessSourceType::User,
            entity_access_db_utils::AccessLevel::Owner,
        )
        .await?;

        entity_access_db_utils::insert_entity_access_row(
            &mut tx,
            call_id,
            entity_access_db_utils::EntityType::Call,
            &channel_id.to_string(),
            entity_access_db_utils::EntityAccessSourceType::Channel,
            entity_access_db_utils::AccessLevel::Edit,
        )
        .await?;

        // `share_with_team` is the pending intent participants toggle during
        // the call, translated into canonical team sharing when the call is
        // archived. Calls in DMs and private channels start private; calls in
        // team and public channels start shared.
        let row = sqlx::query!(
            r#"
            INSERT INTO calls (id, channel_id, room_name, created_by, share_permission_id, share_with_team, recording_enabled, require_consent)
            VALUES (
                $1, $2, $3, $4, $5,
                (SELECT c.channel_type NOT IN ('direct_message', 'private') FROM comms_channels c WHERE c.id = $2),
                $6, $7
            )
            ON CONFLICT (channel_id) DO NOTHING
            RETURNING id, channel_id, room_name, created_by, created_at, egress_id
            "#,
            call_id,
            channel_id,
            room_name,
            created_by.as_ref(),
            share_permission_id,
            recording.recording_enabled,
            recording.require_consent,
        )
        .fetch_optional(tx.as_mut())
        .await?;

        // Another request won the race: drop everything, including the
        // provisional permission rows, by never committing.
        let Some(r) = row else {
            return Ok(None);
        };

        // The insert above created the durable entity through its trigger.
        if channel_thread {
            sqlx::query!(
                "UPDATE call_entities SET discussion = 'channel_thread' WHERE id = $1",
                call_id,
            )
            .execute(tx.as_mut())
            .await?;
        }

        tx.commit().await?;

        Ok(Some(Call {
            id: r.id,
            channel_id: r.channel_id,
            room_name: r.room_name,
            created_by: r.created_by,
            created_at: r.created_at,
            egress_id: r.egress_id,
        }))
    }

    async fn get_call_by_id(&self, call_id: &Uuid) -> Result<Option<Call>, Self::Err> {
        let row = sqlx::query!(
            "SELECT id, channel_id, room_name, created_by, created_at, egress_id FROM calls WHERE id = $1",
            call_id,
        ).fetch_optional(&self.pool).await?;
        Ok(row.map(|call| Call {
            id: call.id,
            channel_id: call.channel_id,
            room_name: call.room_name,
            created_by: call.created_by,
            created_at: call.created_at,
            egress_id: call.egress_id,
        }))
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_by_channel_id(&self, channel_id: &Uuid) -> Result<Option<Call>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT id, channel_id, room_name, created_by, created_at, egress_id
            FROM calls
            WHERE channel_id = $1
            "#,
            channel_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map(|opt| {
            opt.map(|row| Call {
                id: row.id,
                channel_id: row.channel_id,
                room_name: row.room_name,
                created_by: row.created_by,
                created_at: row.created_at,
                egress_id: row.egress_id,
            })
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_active_call_by_channel(
        &self,
        channel_id: &Uuid,
    ) -> Result<Option<Call>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT id, channel_id, room_name, created_by, created_at, egress_id
            FROM calls
            WHERE channel_id = $1
            "#,
            channel_id,
        )
        .fetch_optional(&self.pool)
        .await
        .map(|opt| {
            opt.map(|row| Call {
                id: row.id,
                channel_id: row.channel_id,
                room_name: row.room_name,
                created_by: row.created_by,
                created_at: row.created_at,
                egress_id: row.egress_id,
            })
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_active_calls_for_user<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Vec<ActiveCallSummary>, Self::Err> {
        // Visibility is plain channel membership, deliberately matching how
        // call_started/call_ended websocket recipients are chosen — badge
        // state and event delivery must agree.
        let rows = sqlx::query!(
            r#"
            SELECT
                c.id AS call_id,
                c.channel_id AS "channel_id!",
                c.created_by,
                c.created_at,
                p.participant_count AS "participant_count!"
            FROM calls c
            JOIN LATERAL (
                SELECT COUNT(*) AS participant_count
                FROM call_participants cp
                WHERE cp.call_id = c.id AND cp.left_at IS NULL
            ) p ON p.participant_count > 0
            WHERE EXISTS (
                SELECT 1 FROM comms_channel_participants ccp
                WHERE ccp.channel_id = c.channel_id
                  AND ccp.user_id = $1
                  AND ccp.left_at IS NULL
            )
            ORDER BY c.created_at DESC
            "#,
            user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| ActiveCallSummary {
                call_id: row.call_id,
                channel_id: row.channel_id,
                created_by: row.created_by,
                created_at: row.created_at,
                participant_count: row.participant_count,
            })
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_by_room_name(&self, room_name: &str) -> Result<Option<Call>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT id, channel_id, room_name, created_by, created_at, egress_id
            FROM calls
            WHERE room_name = $1
            "#,
            room_name,
        )
        .fetch_optional(&self.pool)
        .await
        .map(|opt| {
            opt.map(|row| Call {
                id: row.id,
                channel_id: row.channel_id,
                room_name: row.room_name,
                created_by: row.created_by,
                created_at: row.created_at,
                egress_id: row.egress_id,
            })
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn add_participant(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<CallParticipant, AddParticipantError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(classify_add_participant_err)?;
        lifecycle::lock_active_call(&mut tx, call_id)
            .await
            .map_err(classify_add_participant_err)?;
        let row = sqlx::query!(
            r#"
            INSERT INTO call_participants (call_id, user_id)
            VALUES ($1, $2)
            ON CONFLICT (call_id, user_id) DO UPDATE SET left_at = NULL, joined_at = now()
            RETURNING call_id, user_id, joined_at
            "#,
            call_id,
            user_id.as_ref(),
        )
        .fetch_one(tx.as_mut())
        .await
        .map_err(classify_add_participant_err)?;

        tx.commit().await.map_err(classify_add_participant_err)?;
        Ok(CallParticipant {
            call_id: row.call_id,
            user_id: row.user_id,
            joined_at: row.joined_at,
        })
    }

    async fn add_meeting_participant(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<CallParticipant, AddParticipantError> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(classify_add_participant_err)?;
        lifecycle::lock_active_call(&mut tx, call_id)
            .await
            .map_err(classify_add_participant_err)?;
        let row = sqlx::query!(
            "INSERT INTO call_participants (call_id, user_id) VALUES ($1, $2) ON CONFLICT (call_id, user_id) DO UPDATE SET left_at = NULL, joined_at = now() RETURNING call_id, user_id, joined_at",
            call_id, user_id.as_ref(),
        ).fetch_one(tx.as_mut()).await.map_err(classify_add_participant_err)?;
        entity_access_db_utils::ensure_call_participant_comment_access(
            tx.as_mut(),
            call_id,
            user_id.copied(),
        )
        .await
        .map_err(|error| AddParticipantError::Repository(error.into()))?;
        tx.commit().await.map_err(classify_add_participant_err)?;
        Ok(CallParticipant {
            call_id: row.call_id,
            user_id: row.user_id,
            joined_at: row.joined_at,
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn find_active_call_for_user(
        &self,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<Option<(Uuid, Option<Uuid>)>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT c.id, c.channel_id
            FROM call_participants cp
            JOIN calls c ON c.id = cp.call_id
            WHERE cp.user_id = $1 AND cp.left_at IS NULL
            LIMIT 1
            "#,
            user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|r| (r.id, r.channel_id)))
    }

    #[tracing::instrument(err, skip(self))]
    async fn remove_participant(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE call_participants
            SET left_at = now()
            WHERE call_id = $1 AND user_id = $2 AND left_at IS NULL
            "#,
            call_id,
            user_id.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn list_active_calls(&self) -> Result<Vec<Call>, Self::Err> {
        sqlx::query_as!(
            Call,
            "SELECT id, channel_id, room_name, created_by, created_at, egress_id FROM calls",
        )
        .fetch_all(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_active_guests(
        &self,
        call_id: &Uuid,
    ) -> Result<Vec<(GuestId, DateTime<Utc>)>, Self::Err> {
        let rows = sqlx::query!(
            "SELECT id, joined_at FROM call_guests WHERE call_id = $1 AND left_at IS NULL",
            call_id,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| (GuestId::from_uuid(row.id), row.joined_at))
            .collect())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_participants(&self, call_id: &Uuid) -> Result<Vec<CallParticipant>, Self::Err> {
        sqlx::query!(
            r#"
            SELECT call_id, user_id, joined_at
            FROM call_participants
            WHERE call_id = $1 AND left_at IS NULL
            ORDER BY joined_at ASC
            "#,
            call_id,
        )
        .fetch_all(&self.pool)
        .await
        .map(|rows| {
            rows.into_iter()
                .map(|row| CallParticipant {
                    call_id: row.call_id,
                    user_id: row.user_id,
                    joined_at: row.joined_at,
                })
                .collect()
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_participant_count(&self, call_id: &Uuid) -> Result<i64, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT (SELECT COUNT(*) FROM call_participants WHERE call_id = $1 AND left_at IS NULL)
                 + (SELECT COUNT(*) FROM call_guests WHERE call_id = $1 AND left_at IS NULL)
                 AS "count!"
            "#,
            call_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_participants_with_team_members(
        &self,
        call_record_id: &Uuid,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            WITH participant_ids AS (
                SELECT p.user_id
                FROM call_record_participants p
                JOIN "User" u ON u.id = p.user_id
                WHERE p.call_record_id = $1
            ),
            participant_team_ids AS (
                SELECT DISTINCT tu.team_id
                FROM team_user tu
                JOIN participant_ids p ON p.user_id = tu.user_id
            ),
            candidate_user_ids AS (
                SELECT user_id FROM participant_ids
                UNION
                SELECT tu.user_id
                FROM team_user tu
                JOIN participant_team_ids t ON t.team_id = tu.team_id
            )
            SELECT DISTINCT user_id AS "user_id!"
            FROM candidate_user_ids
            ORDER BY user_id ASC
            "#,
            call_record_id,
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                MacroUserIdStr::try_from(row.user_id).map_err(|e| sqlx::Error::Decode(Box::new(e)))
            })
            .collect()
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_call_record_people(&self, call_record_id: &Uuid) -> Result<CallPeople, Self::Err> {
        let user_ids = sqlx::query_scalar!(
            r#"
            SELECT p.user_id AS "user_id!"
            FROM call_record_participants p
            WHERE p.call_record_id = $1
            UNION
            SELECT m.user_id
            FROM call_records cr
            JOIN call_meetings m ON m.id = cr.meeting_id
            WHERE cr.id = $1
            "#,
            call_record_id,
        )
        .fetch_all(&self.pool)
        .await?
        .into_iter()
        // A malformed stored id names nobody we can match, so skip it rather
        // than failing the whole lookup for the people who do parse.
        .filter_map(|user_id| match MacroUserIdStr::try_from(user_id.clone()) {
            Ok(user_id) => Some(user_id),
            Err(error) => {
                tracing::warn!(%call_record_id, user_id, error = ?error, "skipping unparsable call participant id");
                None
            }
        })
        .collect();

        // A meeting link lives in the location, description or conference url
        // of the owner's calendar event; its token is unique, so a substring
        // match on the owner's events finds it.
        let invitee_emails = sqlx::query_scalar!(
            r#"
            SELECT DISTINCT LOWER(a.email) AS "email!"
            FROM call_records cr
            JOIN call_meetings m ON m.id = cr.meeting_id
            JOIN calendar_events e ON e.owner_id = m.user_id
            JOIN calendar_event_attendees a ON a.event_id = e.id
            WHERE cr.id = $1
              AND (
                  STRPOS(e.location, m.share_token) > 0
                  OR STRPOS(e.description, m.share_token) > 0
                  OR STRPOS(e.conference_url, m.share_token) > 0
              )
              -- Meeting links are reused, so only the event the call took
              -- place in counts: it, or one of its occurrences, overlaps the
              -- call. All-day dates are local to the event, so they match
              -- calls within a day either side.
              AND (
                  (e.starts_at IS NOT NULL
                      AND tstzrange(e.starts_at, e.ends_at) && tstzrange(cr.started_at, cr.ended_at))
                  OR (e.start_date IS NOT NULL
                      AND daterange(e.start_date, e.end_date) && daterange(
                          (cr.started_at - interval '1 day')::date,
                          (cr.ended_at + interval '1 day')::date,
                          '[]'
                      ))
                  OR EXISTS (
                      SELECT 1 FROM calendar_event_occurrences o
                      WHERE o.event_id = e.id
                        AND o.owner_id = e.owner_id
                        AND NOT o.is_cancelled
                        AND (
                            o.timed_span && tstzrange(cr.started_at, cr.ended_at)
                            OR o.day_span && daterange(
                                (cr.started_at - interval '1 day')::date,
                                (cr.ended_at + interval '1 day')::date,
                                '[]'
                            )
                        )
                  )
              )
            "#,
            call_record_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(CallPeople {
            user_ids,
            invitee_emails,
        })
    }

    #[tracing::instrument(err, skip(self))]
    async fn is_participant(&self, call_id: &Uuid, user_id: &str) -> Result<bool, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM call_participants
                WHERE call_id = $1 AND user_id = $2 AND left_at IS NULL
            ) as "exists!"
            "#,
            call_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn record_decline(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'_>,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            INSERT INTO call_declines (call_id, user_id)
            VALUES ($1, $2)
            ON CONFLICT (call_id, user_id) DO NOTHING
            "#,
            call_id,
            user_id.as_ref(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn has_declined(&self, call_id: &Uuid, user_id: &str) -> Result<bool, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT EXISTS(
                SELECT 1 FROM call_declines
                WHERE call_id = $1 AND user_id = $2
            ) as "exists!"
            "#,
            call_id,
            user_id,
        )
        .fetch_one(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete_call(&self, call_id: &Uuid) -> Result<(), Self::Err> {
        let mut tx = self.pool.begin().await?;

        sqlx::query!(
            r#"
            DELETE FROM calls WHERE id = $1
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await?;
        // Archival moves a call by deleting its `calls` row, so only this
        // delete, which drops the call outright, takes its parts with it. A
        // discarded part whose files are still pending stays, so the call
        // sweeper still deletes them from storage.
        sqlx::query!(
            r#"
            DELETE FROM call_recording_parts
             WHERE call_id = $1
               AND NOT (discarded_at IS NOT NULL AND files_deleted_at IS NULL)
            "#,
            call_id,
        )
        .execute(tx.as_mut())
        .await?;

        entity_access_db_utils::delete_entity_access_rows(
            &mut tx,
            call_id,
            entity_access_db_utils::EntityType::Call,
        )
        .await?;

        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn set_egress_id(&self, call_id: &Uuid, egress_id: &str) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE calls SET egress_id = $2 WHERE id = $1
            "#,
            call_id,
            egress_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn attach_meeting_recording(
        &self,
        call_id: &Uuid,
        room_name: &str,
        egress_id: &str,
    ) -> Result<bool, Self::Err> {
        // Each statement matches the room, so a recorder that started for an
        // earlier session of a resumed meeting never takes over the live
        // session's egress. A recorder that started after the owner stopped
        // the recording is never attached, so the caller stops it and nothing
        // it captured reaches the record.

        // A resumed meeting's session records into the part its resume
        // opened (it starts with the session). Like a stop, archival ends
        // that part under its row lock, so the recorder is either attached
        // first and stopped by the archive, or refused here.
        let resumed_part = sqlx::query!(
            r#"
            UPDATE call_recording_parts p
               SET egress_id = $3
              FROM calls c
             WHERE c.id = $1 AND c.room_name = $2
               AND p.call_id = c.id
               AND p.started_at = c.created_at
               AND p.stopped_at IS NULL
               AND p.egress_id IS NULL
            "#,
            call_id,
            room_name,
            egress_id,
        )
        .execute(&self.pool)
        .await?;

        // The call's own row names its live session's recorder, for the
        // archive's teardown. This UPDATE takes the same row lock as
        // archival: if it wins, archival copies the egress ID. Without a
        // resumed part, it attaches only to a call never stopped (no parts):
        // each later part attaches its own recorder (`attach_recording_part`).
        let active = sqlx::query!(
            r#"
            UPDATE calls SET egress_id = $3
             WHERE id = $1 AND room_name = $2
               AND recording_stopped_at IS NULL
               AND ($4 OR NOT EXISTS (SELECT 1 FROM call_recording_parts WHERE call_id = $1))
            "#,
            call_id,
            room_name,
            egress_id,
            resumed_part.rows_affected() > 0,
        )
        .execute(&self.pool)
        .await?;
        if active.rows_affected() > 0 {
            return Ok(true);
        }

        // Refused because the owner discarded the live session's recording
        // meanwhile: the recorder still uploads what it captured before, so
        // it goes on the session's first part, discarded, where its file is
        // deleted when it finishes (or by the call sweeper), never attached.
        let discarded = sqlx::query!(
            r#"
            UPDATE call_recording_parts p
               SET egress_id = $3,
                   files_deleted_at = NULL
              FROM calls c
             WHERE c.id = $1 AND c.room_name = $2
               AND p.call_id = c.id
               AND p.started_at = c.created_at
               AND p.discarded_at IS NOT NULL
               AND p.egress_id IS NULL
            "#,
            call_id,
            room_name,
            egress_id,
        )
        .execute(&self.pool)
        .await?;
        if discarded.rows_affected() > 0 {
            return Ok(false);
        }

        // If archival won, the later statements see the committed archived
        // session under READ COMMITTED: the call's first session is the
        // record's own row.
        let first = sqlx::query!(
            r#"
            UPDATE call_records SET egress_id = $3
             WHERE id = $1 AND room_name = $2
               AND recording_stopped_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM call_recording_parts WHERE call_id = $1)
            "#,
            call_id,
            room_name,
            egress_id,
        )
        .execute(&self.pool)
        .await?;
        if first.rows_affected() > 0 {
            return Ok(false);
        }

        // A later session's part, which its archive ended with the session,
        // so its file still reaches the record.
        sqlx::query!(
            r#"
            UPDATE call_recording_parts p
               SET egress_id = $3
              FROM call_record_sessions s
             WHERE s.room_name = $2 AND s.call_record_id = $1
               AND p.call_id = $1
               AND p.started_at = s.started_at
               AND p.stopped_at >= s.ended_at
               AND p.egress_id IS NULL
            "#,
            call_id,
            room_name,
            egress_id,
        )
        .execute(&self.pool)
        .await?;
        Ok(false)
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_team_share_facts(&self, call_id: &Uuid) -> Result<TeamShareFacts, CallError> {
        team_share::get_team_share_facts(&self.pool, call_id).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn toggle_share_with_team(
        &self,
        call_id: &Uuid,
    ) -> Result<(bool, Option<Uuid>), CallError> {
        let row = sqlx::query!(
            r#"
            UPDATE calls
               SET share_with_team = NOT share_with_team
             WHERE id = $1
            RETURNING share_with_team, channel_id
            "#,
            call_id,
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| edit::archived_call_conflict(call_id))?;
        Ok((row.share_with_team, row.channel_id))
    }

    async fn archive_call(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> Result<ArchivedCall, CallError> {
        self.archive_session(call_id, room_name, false, None)
            .await?
            .ok_or_else(|| CallError::NotFound(call_id.to_string()))
    }
    async fn archive_call_if_empty(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> Result<Option<ArchivedCall>, CallError> {
        self.archive_session(call_id, room_name, true, None).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn set_recording_key_by_egress_id(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> Result<Option<(Uuid, Option<Uuid>)>, Self::Err> {
        let first = sqlx::query!(
            r#"
            UPDATE call_records SET recording_key = $2 WHERE egress_id = $1
            RETURNING id, channel_id
            "#,
            egress_id,
            recording_key,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(first.map(|record| (record.id, record.channel_id)))
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_ended_session_call(&self, room_name: &str) -> Result<Option<Uuid>, Self::Err> {
        // A call's first session ran in a room named after the call id; its
        // later sessions are found by room name.
        let first_session_call_id = Uuid::parse_str(room_name).ok();
        sqlx::query_scalar!(
            r#"
            SELECT ended.id AS "id!"
            FROM (
                SELECT cr.id FROM call_records cr WHERE cr.id = $2 AND cr.room_name = $1
                UNION ALL
                SELECT s.call_record_id FROM call_record_sessions s WHERE s.room_name = $1
            ) ended
            WHERE NOT EXISTS (SELECT 1 FROM calls WHERE room_name = $1)
            LIMIT 1
            "#,
            room_name,
            first_session_call_id,
        )
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    async fn set_active_call_recording_key(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> Result<bool, Self::Err> {
        let result = sqlx::query!(
            r#"
            UPDATE calls SET recording_key = $2 WHERE egress_id = $1
            "#,
            egress_id,
            recording_key,
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(err, skip(self))]
    async fn set_recording_started_at_by_egress_id(
        &self,
        egress_id: &str,
        started_at: chrono::DateTime<chrono::Utc>,
    ) -> Result<bool, Self::Err> {
        // A part's recorder; part 0's is also the call's own, below.
        let part = sqlx::query!(
            r#"
            UPDATE call_recording_parts
               SET recording_started_at = $2
             WHERE egress_id = $1
               AND recording_started_at IS NULL
            "#,
            egress_id,
            started_at,
        )
        .execute(&self.pool)
        .await?;
        let active = sqlx::query!(
            r#"
            UPDATE calls
               SET recording_started_at = $2
             WHERE egress_id = $1
               AND recording_started_at IS NULL
            "#,
            egress_id,
            started_at,
        )
        .execute(&self.pool)
        .await?;
        if active.rows_affected() > 0 {
            return Ok(true);
        }

        // Fall through: if the call already archived (rare race), persist on
        // the archived row instead.
        let archived = sqlx::query!(
            r#"
            UPDATE call_records
               SET recording_started_at = $2
             WHERE egress_id = $1
               AND recording_started_at IS NULL
            "#,
            egress_id,
            started_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(archived.rows_affected() > 0 || part.rows_affected() > 0)
    }

    #[tracing::instrument(err, skip(self, segment))]
    async fn create_transcript_segment(
        &self,
        call_id: &Uuid,
        room_name: &str,
        segment: &TranscriptSegmentRequest,
        voice_id: Option<Uuid>,
    ) -> Result<(), Self::Err> {
        // The call's row lock, which a discard takes `FOR UPDATE`: a discard
        // under way finishes first and is read here, and one that starts
        // later waits for this segment, and deletes it. The insert below
        // stores it only while the session in this room is live: once it is
        // archived (and perhaps resumed in another room) the line belongs to
        // nothing, though its first audio still anchors its part below.
        let mut tx = self.pool.begin().await?;
        let call = sqlx::query!(
            "SELECT room_name, recording_discarded_at FROM calls WHERE id = $1 FOR KEY SHARE",
            call_id,
        )
        .fetch_optional(tx.as_mut())
        .await?;
        if let Some(discarded_at) = call
            .as_ref()
            .and_then(|call| call.recording_discarded_at)
            .filter(|discarded_at| segment.started_at < *discarded_at)
        {
            // A voice made for this segment after the discard deleted the
            // call's voices is the discarded speech's too.
            let voices = match voice_id {
                Some(voice_id) => sqlx::query!(
                    r#"
                        DELETE FROM voice
                         WHERE id = $1 AND source_call_id = $2 AND source_spoken_at < $3
                        "#,
                    voice_id,
                    call_id,
                    discarded_at,
                )
                .execute(tx.as_mut())
                .await?
                .rows_affected(),
                None => 0,
            };
            tx.commit().await?;
            tracing::info!(call_id = %call_id, voices_deleted = voices, "dropped a transcript segment said before the recording was discarded");
            return Ok(());
        }
        if call.is_none_or(|call| call.room_name != room_name) {
            tracing::info!(call_id = %call_id, "dropped a transcript segment that arrived after its session was archived");
        }

        // The voice is stored only while it exists: a discard (of this call,
        // or of the call whose speech it was made from) may have deleted it
        // since ingest looked it up, and the line is kept without it.
        sqlx::query!(
            r#"
            INSERT INTO call_transcripts (call_id, segment_id, speaker_id, diarized_speaker_id, content, started_at, ended_at, voice_id, sequence_num)
            SELECT $1, $2, $3, $4, $5, $6, $7, (SELECT id FROM voice WHERE id = $8), (
                SELECT COALESCE(MAX(sequence_num), 0) + 1
                FROM call_transcripts
                WHERE call_id = $1
            )
            FROM calls
            WHERE id = $1 AND room_name = $9
            ON CONFLICT (call_id, segment_id) DO NOTHING
            "#,
            call_id,
            segment.segment_id,
            segment.speaker_id,
            segment.diarized_speaker_id,
            segment.content,
            segment.started_at,
            segment.ended_at,
            voice_id,
            room_name,
        )
        .execute(tx.as_mut())
        .await?;

        // The agent's first-audio-frame wall-clock is a more accurate
        // recording-timeline anchor than the `egress_started` webhook's
        // envelope time (which fires when egress bootstraps, ~seconds
        // before any audio frame is encoded). Overwrite the column when:
        //   - it's still NULL (no webhook yet), OR
        //   - the existing value is at exact second precision (i.e., from
        //     the webhook, which stores `from_timestamp(secs, 0)`), OR
        //   - the new value is earlier than the existing agent value
        //     (across multiple participants, take the earliest first-audio).
        //
        // A call stopped and resumed anchors each part on its own recorder:
        // the agent dispatched at a resume starts with that part, so its first
        // audio frame goes to the part it falls in, and never to the call's
        // own value, which is part 0's.
        if let Some(stream_started_at) = segment.stream_started_at {
            sqlx::query!(
                r#"
                UPDATE call_recording_parts
                SET recording_started_at = $1
                WHERE call_id = $2
                  AND discarded_at IS NULL
                  AND started_at <= $1
                  AND (stopped_at IS NULL OR $1 < stopped_at)
                  AND (
                    recording_started_at IS NULL
                    OR recording_started_at = date_trunc('second', recording_started_at)
                    OR $1 < recording_started_at
                  )
                "#,
                stream_started_at,
                call_id,
            )
            .execute(tx.as_mut())
            .await?;
            let active = sqlx::query!(
                r#"
                UPDATE calls
                SET recording_started_at = $1
                WHERE id = $2 AND room_name = $3
                  AND NOT EXISTS (
                    SELECT 1 FROM call_recording_parts
                     WHERE call_id = $2 AND part_index = 0 AND stopped_at <= $1
                  )
                  AND (
                    recording_started_at IS NULL
                    OR recording_started_at = date_trunc('second', recording_started_at)
                    OR $1 < recording_started_at
                  )
                "#,
                stream_started_at,
                call_id,
                room_name,
            )
            .execute(tx.as_mut())
            .await?;

            // Race fallback: if `archive_call` moved the session to the
            // archive between transcript-ingest's lookup and now, the active
            // UPDATE affects 0 rows. Apply the same conditional update to the
            // record's own row when it was the call's first session; a later
            // session of a resumed meeting is a part, anchored above. A
            // record whose recording was discarded has no recording of its
            // own to anchor. Mirrors `set_recording_started_at_by_egress_id`.
            if active.rows_affected() == 0 {
                sqlx::query!(
                    r#"
                    UPDATE call_records
                    SET recording_started_at = $1
                    WHERE id = $2 AND room_name = $3
                      AND recording_discarded_at IS NULL
                      AND NOT EXISTS (
                        SELECT 1 FROM call_recording_parts
                         WHERE call_id = $2 AND part_index = 0 AND stopped_at <= $1
                      )
                      AND (
                        recording_started_at IS NULL
                        OR recording_started_at = date_trunc('second', recording_started_at)
                        OR $1 < recording_started_at
                      )
                    "#,
                    stream_started_at,
                    call_id,
                    room_name,
                )
                .execute(tx.as_mut())
                .await?;
            }
        }

        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    #[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
    async fn get_transcript_voice_id_for_speaker(
        &self,
        call_id: &Uuid,
        speaker_id: &str,
        diarized_speaker_id: Option<&str>,
    ) -> Result<Option<Uuid>, Self::Err> {
        sqlx::query_scalar::<_, Uuid>(
            r#"
            SELECT voice_id
            FROM call_transcripts
            WHERE call_id = $1
              AND voice_id IS NOT NULL
              AND (
                  ($3::text IS NOT NULL AND diarized_speaker_id = $3)
                  OR ($3::text IS NULL AND diarized_speaker_id IS NULL AND speaker_id = $2)
              )
            ORDER BY sequence_num ASC
            LIMIT 1
            "#,
        )
        .bind(call_id)
        .bind(speaker_id)
        .bind(diarized_speaker_id)
        .fetch_optional(&self.pool)
        .await
    }

    #[tracing::instrument(err, skip(self))]
    #[allow(clippy::disallowed_methods, reason = "legacy code. fix later")]
    async fn get_call_record_by_call_id(
        &self,
        call_id: &Uuid,
    ) -> Result<Option<CallRecord>, Self::Err> {
        // Use a read-only snapshot-isolation transaction so the call row and its
        // participants/transcripts all reflect the same point in time. Without this,
        // a concurrent `archive_call` can move rows from `calls` -> `call_records`
        // between our SELECTs, leaving us with an "active" call row but empty
        // participants/transcript (or vice versa). REPEATABLE READ gives a stable
        // snapshot; READ ONLY avoids blocking writers.
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
            .execute(&mut *tx)
            .await?;

        // Try active `calls` first.
        if let Some(active) = sqlx::query!(
            r#"
            SELECT c.id, c.channel_id, c.room_name, c.created_by, c.created_at, c.egress_id, c.recording_key, c.preview_url, c.recording_started_at, c.recording_enabled, c.recording_stopped_at,
                   c.recording_discarded_at, c.recording_discarded_by,
                   (SELECT title FROM call_meetings WHERE id = c.meeting_id) AS custom_name,
                   c.share_with_team,
                   ce.discussion,
                   sp.team_share_access_level AS "team_share_access_level?: AccessLevel"
            FROM calls c
            JOIN call_entities ce ON ce.id = c.id
            JOIN "SharePermission" sp ON sp.id = c.share_permission_id
            WHERE c.id = $1
            "#,
            call_id,
        )
        .fetch_optional(&mut *tx)
        .await?
        {
            let recording_parts = recording::read_recording_parts(&mut *tx, call_id).await?;
            let participants = sqlx::query!(
                r#"
                SELECT user_id, joined_at, left_at
                FROM call_participants
                WHERE call_id = $1
                ORDER BY joined_at ASC
                "#,
                call_id,
            )
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|row| CallRecordParticipant {
                user_id: row.user_id,
                joined_at: row.joined_at,
                left_at: row.left_at,
            })
            .collect();

            let guests = sqlx::query!(
                r#"
                SELECT id, display_name, joined_at, left_at
                FROM call_guests
                WHERE call_id = $1
                ORDER BY joined_at ASC
                "#,
                call_id,
            )
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|row| CallRecordGuest {
                id: GuestId::from_uuid(row.id),
                display_name: row.display_name,
                joined_at: row.joined_at,
                left_at: row.left_at,
            })
            .collect();

            let transcript = sqlx::query!(
                r#"
                SELECT id, segment_id, speaker_id, diarized_speaker_id, content, started_at, ended_at, sequence_num
                FROM call_transcripts
                WHERE call_id = $1
                ORDER BY sequence_num ASC
                "#,
                call_id,
            )
            .fetch_all(&mut *tx)
            .await?
            .into_iter()
            .map(|row| CallRecordTranscriptSegment {
                transcript_id: row.id,
                segment_id: Some(row.segment_id),
                speaker_id: row.speaker_id,
                diarized_speaker_id: row.diarized_speaker_id,
                content: row.content,
                started_at: row.started_at,
                ended_at: row.ended_at,
                sequence_num: row.sequence_num,
            })
            .collect();

            tx.commit().await?;
            return Ok(Some(CallRecord {
                call_id: active.id,
                user_access_level: None,
                channel_id: active.channel_id,
                discussion: crate::domain::models::CallDiscussion::from_stored(
                    &active.discussion,
                    active.id,
                    active.channel_id,
                ),
                room_name: Some(active.room_name),
                created_by: active.created_by,
                started_at: active.created_at,
                ended_at: None,
                duration_ms: None,
                egress_id: active.egress_id,
                recording_started_at: active.recording_started_at,
                recording_key: active.recording_key,
                preview_key: active.preview_url,
                recording_url: None,
                recording_preview_url: None,
                channel_name: None,
                custom_name: active.custom_name,
                summary: None,
                recording_enabled: active.recording_enabled,
                recording_stopped_at: active.recording_stopped_at,
                recording_discarded_at: active.recording_discarded_at,
                recording_discarded_by: active.recording_discarded_by,
                recording_parts,
                // Live calls report the pending toggle; canonical state is
                // written when the call is archived.
                share_with_team: active.share_with_team,
                team_share_access_level: active.team_share_access_level,
                is_active: true,
                status: None,
                viewer_has_declined: false,
                participants,
                guests,
                transcript,
                source: None,
                imported: false,
            }));
        }

        // Fall back to archived `call_records`.
        let Some(archived) = sqlx::query!(
            r#"
            SELECT cr.id, cr.channel_id, cr.room_name, cr.created_by, cr.started_at, cr.ended_at, cr.duration_ms, cr.egress_id, cr.recording_key, cr.preview_url, cr.recording_started_at, cr.recording_enabled, cr.recording_stopped_at, cr.custom_name, cr.summary,
                   cr.recording_discarded_at, cr.recording_discarded_by,
                   ce.discussion,
                   sp.team_share_access_level AS "team_share_access_level?: AccessLevel"
            FROM call_records cr
            JOIN call_entities ce ON ce.id = cr.id
            JOIN "SharePermission" sp ON sp.id = cr.share_permission_id
            WHERE cr.id = $1
            "#,
            call_id,
        )
        .fetch_optional(&mut *tx)
        .await?
        else {
            // Imported calls never had a room, so they live only in `call_entities`.
            let imported = imported::read_imported_call_record(&mut tx, call_id).await?;
            tx.commit().await?;
            return Ok(imported);
        };
        let recording_parts = recording::read_recording_parts(&mut *tx, call_id).await?;

        let participants = sqlx::query!(
            r#"
            SELECT user_id, joined_at, left_at
            FROM call_record_participants
            WHERE call_record_id = $1
            ORDER BY joined_at ASC
            "#,
            call_id,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| CallRecordParticipant {
            user_id: row.user_id,
            joined_at: row.joined_at,
            left_at: row.left_at,
        })
        .collect();

        let guests = sqlx::query!(
            r#"
            SELECT id, display_name, joined_at, left_at
            FROM call_record_guests
            WHERE call_record_id = $1
            ORDER BY joined_at ASC
            "#,
            call_id,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| CallRecordGuest {
            id: GuestId::from_uuid(row.id),
            display_name: row.display_name,
            joined_at: row.joined_at,
            left_at: row.left_at,
        })
        .collect();

        let transcript = sqlx::query!(
            r#"
            SELECT id, segment_id, speaker_id, diarized_speaker_id, custom_speaker, content, started_at, ended_at, sequence_num
            FROM call_record_transcripts
            WHERE call_record_id = $1
            ORDER BY sequence_num ASC
            "#,
            call_id,
        )
        .fetch_all(&mut *tx)
        .await?
        .into_iter()
        .map(|row| CallRecordTranscriptSegment {
            transcript_id: row.id,
            segment_id: row.segment_id,
            speaker_id: row.custom_speaker.unwrap_or(row.speaker_id),
            diarized_speaker_id: row.diarized_speaker_id,
            content: row.content,
            started_at: row.started_at,
            ended_at: row.ended_at,
            sequence_num: row.sequence_num,
        })
        .collect();

        tx.commit().await?;
        Ok(Some(CallRecord {
            call_id: archived.id,
            user_access_level: None,
            channel_id: archived.channel_id,
            discussion: crate::domain::models::CallDiscussion::from_stored(
                &archived.discussion,
                archived.id,
                archived.channel_id,
            ),
            room_name: Some(archived.room_name),
            created_by: archived.created_by,
            started_at: archived.started_at,
            ended_at: Some(archived.ended_at),
            duration_ms: Some(archived.duration_ms),
            egress_id: archived.egress_id,
            recording_started_at: archived.recording_started_at,
            recording_key: archived.recording_key,
            preview_key: archived.preview_url,
            recording_url: None,
            recording_preview_url: None,
            channel_name: None,
            custom_name: archived.custom_name,
            summary: archived.summary,
            recording_enabled: archived.recording_enabled,
            recording_stopped_at: archived.recording_stopped_at,
            recording_discarded_at: archived.recording_discarded_at,
            recording_discarded_by: archived.recording_discarded_by,
            recording_parts,
            share_with_team: archived.team_share_access_level.is_some(),
            team_share_access_level: archived.team_share_access_level,
            is_active: false,
            status: None,
            viewer_has_declined: false,
            participants,
            guests,
            transcript,
            source: None,
            imported: false,
        }))
    }

    #[tracing::instrument(err, skip(self, call_ids), fields(num_call_ids = call_ids.len()))]
    async fn batch_get_call_record_previews<'a>(
        &self,
        call_ids: &[Uuid],
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Vec<CallRecordPreview>, Self::Err> {
        if call_ids.is_empty() {
            return Ok(Vec::new());
        }

        // Deduplicate ids while preserving first-occurrence order for the response.
        let mut seen = HashSet::new();
        let unique_call_ids: Vec<Uuid> = call_ids
            .iter()
            .copied()
            .filter(|id| seen.insert(*id))
            .collect();

        // Single query across both `calls` (active) and `call_records` (archived).
        // A resumed scheduled meeting is in both while it is live again; the
        // live row wins below.
        let rows = sqlx::query!(
            r#"
            SELECT
                id as "call_id!",
                channel_id as "channel_id?",
                created_at as "started_at!",
                NULL::timestamptz as "ended_at",
                (SELECT title FROM call_meetings WHERE id = calls.meeting_id) as "custom_name"
            FROM calls
            WHERE id = ANY($1)
            UNION ALL
            SELECT
                id as "call_id!",
                channel_id as "channel_id?",
                started_at as "started_at!",
                ended_at as "ended_at",
                custom_name as "custom_name"
            FROM call_records
            WHERE id = ANY($1)
            "#,
            &unique_call_ids,
        )
        .fetch_all(&self.pool)
        .await?;

        struct Found {
            channel_id: Option<Uuid>,
            started_at: chrono::DateTime<Utc>,
            ended_at: Option<chrono::DateTime<Utc>>,
            custom_name: Option<String>,
        }

        let mut found: HashMap<Uuid, Found> = HashMap::with_capacity(rows.len());
        for row in rows {
            let live = row.ended_at.is_none();
            let hit = Found {
                channel_id: row.channel_id,
                started_at: row.started_at,
                ended_at: row.ended_at,
                custom_name: row.custom_name,
            };
            // An id found twice is live again: keep its live row.
            match found.entry(row.call_id) {
                std::collections::hash_map::Entry::Occupied(mut entry) if live => {
                    entry.insert(hit);
                }
                std::collections::hash_map::Entry::Occupied(_) => {}
                std::collections::hash_map::Entry::Vacant(entry) => {
                    entry.insert(hit);
                }
            }
        }

        let unique_channel_ids: Vec<Uuid> = {
            let mut seen = HashSet::new();
            found
                .values()
                .filter_map(|f| f.channel_id)
                .filter(|id| seen.insert(*id))
                .collect()
        };

        let channel_names =
            batch_resolve_channel_names(&self.pool, &unique_channel_ids, user_id).await?;

        let previews = unique_call_ids
            .into_iter()
            .map(|call_id| match found.remove(&call_id) {
                Some(f) => CallRecordPreview::Exists(CallRecordPreviewData {
                    call_id,
                    channel_id: f.channel_id,
                    channel_name: f.channel_id.and_then(|id| channel_names.get(&id).cloned()),
                    custom_name: f.custom_name,
                    started_at: f.started_at,
                    ended_at: f.ended_at,
                }),
                None => CallRecordPreview::DoesNotExist(WithCallId { call_id }),
            })
            .collect();

        Ok(previews)
    }

    #[tracing::instrument(
        err,
        skip(self, user_id, filter),
        fields(
            filter.call_ids = tracing::field::Empty,
            filter.channel_ids = tracing::field::Empty,
            filter.status = tracing::field::Empty,
            filter.property_clauses = tracing::field::Empty,
            rows = tracing::field::Empty,
        )
    )]
    async fn get_call_records_by_user<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
        limit: u32,
        filter: &LiteralTree<CallLiteral>,
        page: CallRecordPage,
    ) -> Result<Vec<CallRecord>, Self::Err> {
        call_list::list_call_records(&self.pool, user_id, limit, filter, page).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_user_profile_picture<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Option<String>, Self::Err> {
        sqlx::query_scalar!(
            r#"
            SELECT mui.profile_picture
            FROM macro_user_info mui
            JOIN "User" u ON mui.macro_user_id = u.macro_user_id
            WHERE u.id = $1 AND mui.profile_picture IS NOT NULL
            LIMIT 1
            "#,
            user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await
        .map(|opt| opt.flatten())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_user_display_name<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Option<String>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT
                NULLIF(mui.first_name,  'N/A') AS first_name,
                NULLIF(mui.last_name,   'N/A') AS last_name
            FROM macro_user_info mui
            JOIN "User" u ON mui.macro_user_id = u.macro_user_id
            WHERE u.id = $1
            LIMIT 1
            "#,
            user_id.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.and_then(|r| match (r.first_name, r.last_name) {
            (None, None) => None,
            (None, Some(last)) => Some(last),
            (Some(first), None) => Some(first),
            (Some(first), Some(last)) => Some(format!("{first} {last}")),
        }))
    }

    #[tracing::instrument(err, skip(self))]
    async fn resolve_channel_name<'a>(
        &self,
        channel_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> Result<Option<String>, Self::Err> {
        let mut map = batch_resolve_channel_names(&self.pool, &[*channel_id], user_id).await?;
        Ok(map.remove(channel_id))
    }

    #[tracing::instrument(err, skip(self))]
    async fn resolve_channel_name_for_viewers<'a>(
        &self,
        channel_id: &Uuid,
        viewer_ids: &[MacroUserIdStr<'a>],
    ) -> Result<HashMap<MacroUserIdStr<'static>, String>, Self::Err> {
        resolve_channel_name_for_viewers(&self.pool, *channel_id, viewer_ids).await
    }

    #[tracing::instrument(err, skip(self))]
    async fn delete_call_record(
        &self,
        call_record_id: &Uuid,
    ) -> Result<Option<DeletedCallRecordStorageKeys>, CallError> {
        let mut tx = self.pool.begin().await?;

        // Lock the record first: a resume locks it before inserting the live
        // session, so either the resume sees no record and starts a new call,
        // or this sees the live session and refuses.
        sqlx::query_scalar!(
            "SELECT id FROM call_records WHERE id = $1 FOR UPDATE",
            call_record_id,
        )
        .fetch_optional(tx.as_mut())
        .await?;
        let live = sqlx::query_scalar!(
            r#"SELECT EXISTS(SELECT 1 FROM calls WHERE id = $1) AS "live!""#,
            call_record_id,
        )
        .fetch_one(tx.as_mut())
        .await?;
        if live {
            return Err(CallError::Conflict(format!(
                "call {call_record_id} is live; delete it once it has ended"
            )));
        }

        // The parts' files, before the record's delete trigger removes them.
        let part_recording_keys: Vec<String> = sqlx::query_scalar!(
            r#"
            DELETE FROM call_recording_parts
             WHERE call_id = $1
            RETURNING recording_key
            "#,
            call_record_id,
        )
        .fetch_all(tx.as_mut())
        .await?
        .into_iter()
        .flatten()
        .collect();

        let row = sqlx::query!(
            r#"
            DELETE FROM call_records WHERE id = $1 RETURNING recording_key, preview_url
            "#,
            call_record_id,
        )
        .fetch_optional(tx.as_mut())
        .await?;

        entity_access_db_utils::delete_entity_access_rows(
            &mut tx,
            call_record_id,
            entity_access_db_utils::EntityType::Call,
        )
        .await?;

        tx.commit().await?;
        Ok(row.map(|r| DeletedCallRecordStorageKeys {
            recording_key: r.recording_key,
            part_recording_keys,
            preview_key: r.preview_url,
        }))
    }

    #[tracing::instrument(skip(self, args), err)]
    async fn patch_call_record(
        &self,
        call_record_id: &Uuid,
        args: &EditCallRecordRepoArgs,
    ) -> Result<(), CallError> {
        let mut tx = self.pool.begin().await?;

        // Canonical team sharing first: it takes the shared guard before any
        // `SharePermission` row lock and refuses an unauthorized team level.
        team_share::apply_team_share(
            &mut tx,
            call_record_id,
            args.share_permission.as_ref(),
            args.team_share.as_ref(),
        )
        .await?;

        if let Some(share_permission) = args.share_permission.as_ref() {
            edit::update_share_permission(&mut tx, call_record_id, share_permission).await?;
        }

        if let Some(share) = args.live_share_with_team {
            edit::set_live_share_with_team(&mut tx, call_record_id, share).await?;
        }

        if let Some(custom_name) = args.custom_name.as_deref() {
            let custom_name = if custom_name.is_empty() {
                None
            } else {
                Some(custom_name)
            };
            edit::set_custom_name(&mut tx, call_record_id, custom_name).await?;
        }

        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(skip(self, assignments), fields(num_assignments = assignments.len()), err)]
    async fn patch_call_transcript_custom_speakers(
        &self,
        call_record_id: &Uuid,
        assignments: &[CustomSpeakerAssignment],
    ) -> Result<(), Self::Err> {
        if assignments.is_empty() {
            return Ok(());
        }
        let mut tx = self.pool.begin().await?;
        edit::set_custom_speakers(&mut tx, call_record_id, assignments).await?;
        tx.commit().await?;
        Ok(())
    }

    #[tracing::instrument(err, skip(self))]
    async fn get_enhanced_call_record_transcripts(
        &self,
        call_record_id: &Uuid,
    ) -> Result<Vec<EnrichedCallTranscript>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT
                id,
                call_record_id,
                segment_id,
                speaker_id,
                diarized_speaker_id,
                custom_speaker,
                voice_id,
                content,
                started_at,
                ended_at,
                sequence_num
            FROM call_record_transcripts
            WHERE call_record_id = $1
            ORDER BY sequence_num ASC
            "#,
            call_record_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| EnrichedCallTranscript {
                id: row.id,
                call_record_id: row.call_record_id,
                segment_id: row.segment_id,
                speaker_id: row.speaker_id,
                diarized_speaker_id: row.diarized_speaker_id,
                custom_speaker: row.custom_speaker,
                voice_id: row.voice_id,
                content: row.content,
                started_at: row.started_at,
                ended_at: row.ended_at,
                sequence_num: row.sequence_num,
            })
            .collect())
    }

    #[tracing::instrument(skip(self, assignments), fields(num_assignments = assignments.len()), err)]
    async fn overwrite_custom_speakers(
        &self,
        assignments: Vec<(Uuid, String)>,
    ) -> Result<(), Self::Err> {
        if assignments.is_empty() {
            return Ok(());
        }

        let (transcript_ids, custom_speakers): (Vec<Uuid>, Vec<String>) =
            assignments.into_iter().unzip();

        sqlx::query!(
            r#"
            UPDATE call_record_transcripts AS t
            SET custom_speaker = u.custom_speaker
            FROM UNNEST($1::uuid[], $2::text[]) AS u(transcript_id, custom_speaker)
            WHERE t.id = u.transcript_id
            "#,
            &transcript_ids,
            &custom_speakers,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Return stable `(macro_user_id, voice_id)` pairs for one archived call.
    ///
    /// `call_record_id` scopes the scan to a single call's archived transcript rows.
    /// A speaker is returned only when every row for that `speaker_id` has the
    /// same non-NULL `diarized_speaker_id`; all distinct non-NULL `voice_id`s
    /// on those rows are returned. Ambiguous, missing, or unresolved speakers
    /// are skipped. The returned `macro_user_id` is the user's canonical
    /// `macro_user.id`, suitable for linking to `voice_id` in `macro_user_voice`.
    #[tracing::instrument(err, skip(self))]
    async fn get_stable_speaker_voices_for_call_record(
        &self,
        call_record_id: &Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            WITH per_speaker AS (
                SELECT
                    u.macro_user_id,
                    COUNT(*) AS total_segments,
                    COUNT(t.diarized_speaker_id) AS diarized_segments,
                    COUNT(DISTINCT t.diarized_speaker_id) AS distinct_diarized_speaker_ids,
                    ARRAY_AGG(DISTINCT t.voice_id) FILTER (WHERE t.voice_id IS NOT NULL) AS voice_ids,
                    MIN(t.sequence_num) AS first_sequence_num
                FROM call_record_transcripts t
                JOIN "User" u
                  ON u.id = t.speaker_id
                 AND u.macro_user_id IS NOT NULL
                WHERE t.call_record_id = $1
                GROUP BY t.speaker_id, u.macro_user_id
            )
            SELECT macro_user_id AS "macro_user_id!", voices.voice_id AS "voice_id!"
            FROM per_speaker
            CROSS JOIN LATERAL UNNEST(voice_ids) AS voices(voice_id)
            WHERE total_segments = diarized_segments
              AND distinct_diarized_speaker_ids = 1
            ORDER BY first_sequence_num ASC, voices.voice_id ASC
            "#,
            call_record_id,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|row| (row.macro_user_id, row.voice_id))
            .collect())
    }

    #[tracing::instrument(skip(self, summary), err)]
    async fn insert_call_summary(
        &self,
        call_id: &Uuid,
        ended_at: DateTime<Utc>,
        summary: &str,
    ) -> Result<bool, Self::Err> {
        // Tolerate missing rows: summarization can race with record deletion,
        // and with a resumed meeting's later session merging into the record.
        let result = sqlx::query!(
            r#"
            UPDATE call_records SET summary = $2 WHERE id = $1 AND ended_at = $3
            "#,
            call_id,
            summary,
            ended_at,
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    #[tracing::instrument(skip(self, name), err)]
    async fn set_custom_name_if_null(&self, call_id: &Uuid, name: &str) -> Result<bool, Self::Err> {
        let mut tx = self.pool.begin().await?;
        let persisted = edit::set_custom_name_if_null(&mut tx, call_id, name).await?;
        tx.commit().await?;
        Ok(persisted)
    }
}
