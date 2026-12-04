//! Port definitions for the call domain.
//!
//! These traits define the contracts that adapters must implement.

use futures::stream::BoxStream;
use std::collections::HashMap;
use std::fmt::Debug;
use std::future::Future;
use std::pin::Pin;

use chrono::{DateTime, Utc};

use entity_access::domain::models::{EditAccessLevel, EntityAccessReceipt, ViewAccessLevel};
use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use item_filters::ast::{LiteralTree, call::CallLiteral};
use notification::domain::models::apple::VoipPushPayload;

use models_permissions::share_permission::team_share::TeamShareFacts;

use crate::domain::models::{
    CallPeople, CallRecordPage, CustomSpeakerAssignment, DeletedCallRecordStorageKeys,
    EditCallRecordRepoArgs, EditCallRecordRequest, EditCallTranscriptRequest,
};

use super::meetings::{
    ActiveMeeting, CreateMeetingRequest, GuestId, GuestJoinRequest, InviteMeetingUsersRequest,
    Meeting, MeetingCallAllocation, MeetingInvitePermissions, MeetingParticipants,
    MeetingPreparation, MeetingRtcParticipant, MeetingToken, UpdateMeetingRequest,
};

use super::models::{
    ActiveCallSummary, ActiveCallsResponse, AddParticipantError, ArchivedCall, Call,
    CallActiveResponse, CallError, CallParticipant, CallRecord, CallRecordPreview,
    CallRecordTranscriptSegment, CallRecordingDiscarded, CallRecordingResumed,
    CallRecordingSettings, CallRecordingState, CallRecordingStopped, CallTokenResponse,
    CallTranscriptCustomSpeakerResult, CallWebhookEvent, DiscardedCallRecording,
    DiscardedPartFiles, EgressS3Config, EnrichedCallTranscript, GetBatchCallRecordPreviewRequest,
    GetBatchCallRecordPreviewResponse, GetCallRecordsRequest, JoinCallRequest, LeaveCallResponse,
    LiveCallParticipant, LiveCallParticipantsResponse, LiveCallsResponse, RecordingPartFile,
    ResumedCallRecording, RingStatusResponse, RtcRoom, StoppedCallRecording,
    TranscriptSegmentRequest, VerifiedRingToken, VoiceSource, VoipPushPayloadRequest,
};

/// Repository port for persisting call state to the database.
#[cfg_attr(test, mockall::automock(type Err = anyhow::Error;))]
pub trait CallRepository: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: Into<anyhow::Error> + Send + Debug;

    /// Whether this account may enter this live call as a participant.
    fn can_join_call(
        &self,
        call_id: &Uuid,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Live calls this account may enter, across channels and invitations.
    fn list_joinable_calls(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Vec<Call>, Self::Err>> + Send;

    /// Whether this account is an agent account.
    fn is_agent_account(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Persist the authenticated client kind on a live participant.
    fn set_participant_client(
        &self,
        call_id: &Uuid,
        user_id: &str,
        client: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Atomically archive a call session whose only active participants have been programs for 60 seconds.
    /// `room_name` names the session; see [`CallRepository::archive_call`].
    fn archive_call_if_program_only(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> impl Future<Output = Result<Option<ArchivedCall>, CallError>> + Send;

    /// Persist an owner-bound room reservation and discard expired reservation metadata.
    fn insert_meeting_preparation(
        &self,
        actor: &str,
        preparation: &MeetingPreparation,
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Atomically bind a live, unused reservation owned by actor to their new meeting.
    fn claim_meeting_preparation(
        &self,
        id: &Uuid,
        actor: &str,
        meeting_id: &Uuid,
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Delete only unused reservations owned by actor; a claimed room cannot be cancelled.
    fn cancel_meeting_preparation(
        &self,
        id: &Uuid,
        actor: &str,
    ) -> impl Future<Output = Result<bool, CallError>> + Send;
    /// Find a claimed, unexpired room that has never been activated as a call.
    fn get_meeting_preparation(
        &self,
        meeting_id: &Uuid,
    ) -> impl Future<Output = Result<Option<MeetingPreparation>, CallError>> + Send;

    /// Persist a standalone invitation or reuse an invitation pinned to a channel call.
    fn create_meeting(
        &self,
        meeting: Meeting,
    ) -> impl Future<Output = Result<Meeting, CallError>> + Send;
    /// Find the invitation for a call. `include_cancelled` exists for the
    /// leave path, where connected participants of a revoked invitation must
    /// still be able to hang up; every other caller wants live links only.
    fn get_meeting_for_call(
        &self,
        call_id: &Uuid,
        include_cancelled: bool,
    ) -> impl Future<Output = Result<Option<Meeting>, CallError>> + Send;
    /// Resolve a live invitation capability.
    fn get_meeting(
        &self,
        token: &MeetingToken,
    ) -> impl Future<Output = Result<Option<Meeting>, CallError>> + Send;
    /// List an owner's most recent uncancelled invitations.
    fn list_meetings(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Vec<Meeting>, CallError>> + Send;
    /// List uncancelled, unscheduled standalone meetings owned, attended, or invited to by the actor.
    /// Only sessions with a connected participant or guest qualify; past attendance
    /// in that same live session allows rejoining, but earlier sessions do not.
    fn list_active_meetings(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<Vec<Meeting>, CallError>> + Send;
    /// Persist authorized invitees for this exact live meeting session, independently
    /// of attendance. Fail if the meeting was cancelled or its active session changed.
    fn add_meeting_invitees<'a>(
        &self,
        meeting_id: &Uuid,
        call_id: &Uuid,
        users: &[MacroUserIdStr<'a>],
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Update metadata when the supplied actor owns the uncancelled invitation.
    fn update_meeting(
        &self,
        meeting_id: &Uuid,
        user_id: &str,
        request: UpdateMeetingRequest,
    ) -> impl Future<Output = Result<Option<Meeting>, CallError>> + Send;
    /// Cancel an invitation when the supplied actor owns it.
    fn cancel_meeting(
        &self,
        meeting_id: &Uuid,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, CallError>> + Send;
    /// Lock the invitation and allocate or reuse its active call.
    ///
    /// A meeting whose latest call ended inside its slot
    /// ([`Meeting::resumes_call`]) resumes that call: a new live session in
    /// the candidate's room under the ended call's id, sharing, owner and
    /// recording choices (`recording` is ignored), and a recording that was
    /// still running when the call ended records on in a new part. Otherwise
    /// a new call starts under the candidate id and keeps `recording`, its
    /// owner's choices at the start. New standalone sessions must have no
    /// team grant or pending team-share intent.
    fn get_or_create_meeting_call(
        &self,
        meeting_id: &Uuid,
        candidate_call_id: &Uuid,
        recording: CallRecordingSettings,
    ) -> impl Future<Output = Result<MeetingCallAllocation, CallError>> + Send;
    /// Persist a validated guest's participation and name.
    ///
    /// Must fail (not silently insert) when the call is no longer active, so
    /// a join racing archival surfaces instead of stranding a guest.
    fn add_guest(
        &self,
        call_id: &Uuid,
        guest_id: GuestId,
        name: &str,
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Reconcile a known guest join or leave without trusting webhook names.
    /// Unknown guest ids are a no-op.
    fn reconcile_guest(
        &self,
        call_id: &Uuid,
        guest_id: GuestId,
        joined: bool,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Create a new call record, or return `None` if one already exists for
    /// this channel (unique-constraint conflict).
    ///
    /// The live `share_with_team` intent starts at its default (on); canonical
    /// team sharing is only written when the call is archived. The call keeps
    /// `recording`, its owner's choices at the start.
    fn create_call<'a>(
        &self,
        call_id: &Uuid,
        channel_id: &Uuid,
        room_name: &str,
        created_by: MacroUserIdStr<'a>,
        channel_thread: bool,
        recording: CallRecordingSettings,
    ) -> impl Future<Output = Result<Option<Call>, CallError>> + Send;

    /// A person's recording choices for the calls they own, or the defaults
    /// when they never changed them.
    fn get_recording_settings(
        &self,
        user_id: &str,
    ) -> impl Future<Output = Result<CallRecordingSettings, Self::Err>> + Send;

    /// Save a person's recording choices for calls they start from now on.
    fn set_recording_settings(
        &self,
        user_id: &str,
        settings: CallRecordingSettings,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// The recording choices an active call started with, whether its owner
    /// has stopped it now, and its recorded stretches, or `None` when no
    /// active call has this id.
    fn get_call_recording(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallRecordingState>, Self::Err>> + Send;

    /// Mark an active call's recording stopped and end the stretch it was
    /// recording, keeping the stop's time when it was already stopped. The
    /// first stop also stores the stretch from the call's start as part 0.
    /// Returns `None` when no active call has this id. From then on no
    /// recorder is attached to the call until it resumes.
    fn mark_recording_stopped(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<StoppedCallRecording>, Self::Err>> + Send;

    /// Stop an active call's recording as [`Self::mark_recording_stopped`]
    /// does, then discard everything recorded or transcribed before now:
    /// every part is marked discarded, the call forgets its own recording
    /// (part 0's), its transcript segments are deleted, and so are the voices
    /// made from them. `actor` is stored as who discarded it. Returns `None`
    /// when no active call has this id. A recorder that finishes later finds
    /// its part discarded, and a transcript segment that began before the
    /// discard is refused, with its voice, so neither reaches the record.
    fn discard_recording(
        &self,
        call_id: &Uuid,
        actor: &str,
    ) -> impl Future<Output = Result<Option<DiscardedCallRecording>, Self::Err>> + Send;

    /// Take discarded stretches, of any call, whose stored files are not yet
    /// deleted from storage, at most `limit`: those tried longest ago (or
    /// never) first, each marked tried now, so files whose delete keeps
    /// failing never hold back newer ones.
    fn list_discarded_files(
        &self,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<DiscardedPartFiles>, Self::Err>> + Send;

    /// Record that a discarded stretch's files, as `files` names them, are
    /// deleted from storage. Returns false when a file stored on it since
    /// keeps it pending.
    fn mark_discarded_files_deleted(
        &self,
        files: &DiscardedPartFiles,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Resume an active call's stopped recording in a new part starting now.
    /// Returns `None` when no active call has this id.
    fn resume_recording(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<ResumedCallRecording>, Self::Err>> + Send;

    /// Attach the recorder started for a resumed part, while that part still
    /// records. Returns false when the owner stopped it (or the call ended)
    /// first: the caller must stop the recorder.
    fn attach_recording_part(
        &self,
        call_id: &Uuid,
        part_index: i16,
        egress_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Hold an active call's recording for one stop, discard or resume, for
    /// at most `RECORDING_CHANGE_LEASE`. Returns when the hold expires, which also
    /// names it, or `None` while another change holds it or when no active
    /// call has this id.
    fn claim_recording_change(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<DateTime<Utc>>, Self::Err>> + Send;

    /// Let go of the hold that expires `until`, so the next stop, discard or
    /// resume of the call's recording may go ahead. A hold that already expired and
    /// was taken by another change stays with it.
    fn release_recording_change(
        &self,
        call_id: &Uuid,
        until: DateTime<Utc>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Read the persisted RTC room for a particular active call session.
    fn get_call_by_id(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Call>, Self::Err>> + Send;

    /// Get an active call by channel ID.
    fn get_call_by_channel_id(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Call>, Self::Err>> + Send;

    /// Check whether an active call exists for a channel. Queries `calls` table only.
    fn get_active_call_by_channel(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Call>, Self::Err>> + Send;

    /// List all active calls in channels where the user is an active member,
    /// newest first. Calls with no active participants are excluded.
    fn get_active_calls_for_user<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<ActiveCallSummary>, Self::Err>> + Send;

    /// Get an active call by its RTC room name.
    fn get_call_by_room_name(
        &self,
        room_name: &str,
    ) -> impl Future<Output = Result<Option<Call>, Self::Err>> + Send;

    /// Add a participant to a call.
    ///
    /// Returns [`AddParticipantError::UserAlreadyActive`] if the DB-level
    /// partial unique index rejects the insert because the user is already
    /// an active participant in another call. Other failures are wrapped in
    /// [`AddParticipantError::Repository`].
    fn add_participant<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<CallParticipant, AddParticipantError>> + Send;

    /// Commit authenticated link participation and grant comment access to this call only, enabling chat.
    fn add_meeting_participant<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<CallParticipant, AddParticipantError>> + Send;

    /// Find the call the user is currently an active participant of, if any.
    /// Scans globally across all channels and returns `(call_id, channel_id)`
    /// for the first active participation row (`left_at IS NULL`).
    fn find_active_call_for_user<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Option<(Uuid, Option<Uuid>)>, Self::Err>> + Send;

    /// Remove a participant from a call.
    fn remove_participant<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Every call session that has not been archived yet.
    fn list_active_calls(&self) -> impl Future<Output = Result<Vec<Call>, Self::Err>> + Send;

    /// Guests still marked present in a call, with when they joined.
    fn get_active_guests(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<(GuestId, DateTime<Utc>)>, Self::Err>> + Send;

    /// Get all active participants for a call.
    fn get_participants(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<CallParticipant>, Self::Err>> + Send;

    /// The people on an archived call: its Macro participants, the owner of
    /// its meeting link, and the invitees of the calendar event carrying that
    /// link.
    fn get_call_record_people(
        &self,
        call_record_id: &Uuid,
    ) -> impl Future<Output = Result<CallPeople, Self::Err>> + Send;

    /// Get the count of active attendees in a call: Macro participants plus
    /// non-account guests. Archival on room-empty keys off this reaching 0.
    fn get_participant_count(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<i64, Self::Err>> + Send;

    /// Fetch the archived call participants plus all users on those
    /// participants' teams.
    ///
    /// The returned user ids are distinct and owned. This is used as the
    /// candidate speaker set for AI-generated archived transcript attribution.
    fn get_call_participants_with_team_members(
        &self,
        call_record_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<MacroUserIdStr<'static>>, Self::Err>> + Send;

    /// Check if a user is already a participant in a call.
    fn is_participant(
        &self,
        call_id: &Uuid,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Record that a user declined an active call. Idempotent: declining the
    /// same call twice keeps the first decline.
    fn record_decline<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Check if a user has declined an active call on any of their devices.
    fn has_declined(
        &self,
        call_id: &Uuid,
        user_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Delete a call record (when the call ends).
    fn delete_call(&self, call_id: &Uuid) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Set the egress (recording) ID on an active call.
    fn set_egress_id(
        &self,
        call_id: &Uuid,
        egress_id: &str,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Attach a recording started asynchronously to the session in
    /// `room_name`. Persists on the live session, or on the archived session
    /// if it ended during startup, unless its owner stopped the recording
    /// first. Returns whether it was attached to a live session in that room;
    /// otherwise the caller must stop egress.
    fn attach_meeting_recording(
        &self,
        call_id: &Uuid,
        room_name: &str,
        egress_id: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Load the canonical team-share facts (persisted creator, the creator's
    /// team, current explicit grant, revision) the owner policy authorizes
    /// against. Works for active and archived calls alike.
    fn get_team_share_facts(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<TeamShareFacts, CallError>> + Send;

    /// Flip the live `share_with_team` intent on an active call. Returns the
    /// new value along with the call's `channel_id`. Archived calls answer
    /// [`CallError::Conflict`]: their team sharing is canonical and edited
    /// through [`CallRepository::patch_call_record`].
    fn toggle_share_with_team(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<(bool, Option<Uuid>), CallError>> + Send;

    /// Archive an active call to the permanent `call_records` and
    /// `call_record_participants` tables, then delete the ephemeral rows.
    /// For channel calls, the live `share_with_team` intent is translated into
    /// canonical team sharing (View for the creator's current team) in the same
    /// transaction. Calls without a channel must archive with team sharing off.
    /// Returns facts committed by the archive transaction.
    ///
    /// `room_name` names the live session to archive. A caller holding a
    /// [`Call`] from before an archive and a resume would otherwise end the
    /// next session; a live row in another room answers
    /// [`CallError::NotFound`], as an already archived call does.
    fn archive_call(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> impl Future<Output = Result<ArchivedCall, CallError>> + Send;

    /// Archive only if there are still no participants while holding the call lock.
    /// `room_name` names the session; see [`CallRepository::archive_call`].
    fn archive_call_if_empty(
        &self,
        call_id: &Uuid,
        room_name: &str,
    ) -> impl Future<Output = Result<Option<ArchivedCall>, CallError>> + Send;

    /// Store the file of a part's recorder (by egress ID). Returns the
    /// part's call, with its channel once the call is archived, and whether
    /// the part was discarded, or `None` when no part has this recorder.
    fn set_recording_part_key(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> impl Future<Output = Result<Option<RecordingPartFile>, Self::Err>> + Send;

    /// Set the recording key on the archived call record whose own (first
    /// session's) recorder is this egress. A later session's recorder is a
    /// part's ([`CallRepository::set_recording_part_key`]).
    ///
    /// Returns the archived call record's `(call_id, channel_id)` context, or
    /// `None` when no record has this egress.
    fn set_recording_key_by_egress_id(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> impl Future<Output = Result<Option<(Uuid, Option<Uuid>)>, Self::Err>> + Send;

    /// The call whose archived session ran in `room_name`, while no live
    /// session uses that room: the room is left over from an ended session.
    fn get_ended_session_call(
        &self,
        room_name: &str,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Set the recording key on an active call (by egress ID).
    ///
    /// Used when `egress_ended` arrives before the call is archived.
    /// Returns `true` if a matching active call was found and updated.
    fn set_active_call_recording_key(
        &self,
        egress_id: &str,
        recording_key: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Set `recording_started_at` on whichever rows currently own the egress —
    /// a recording part, active `calls`, then archived `call_records` — driven by the
    /// `egress_started` webhook. Idempotent: only sets the column when it is
    /// still `NULL` so a duplicate or retried webhook can't overwrite a
    /// previously captured start time.
    fn set_recording_started_at_by_egress_id(
        &self,
        egress_id: &str,
        started_at: chrono::DateTime<chrono::Utc>,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Insert a transcript segment for the live session in `room_name`. When
    /// `voice_id` is `Some`, it's stored on the row so the call-finished
    /// pipeline can resolve the speaker to a macro user. A segment whose
    /// session has ended is dropped, and so is one that began before the
    /// owner discarded the recording: a discard racing this write either sees
    /// the segment and deletes it, or the write sees the discard.
    fn create_transcript_segment(
        &self,
        call_id: &Uuid,
        room_name: &str,
        segment: &TranscriptSegmentRequest,
        voice_id: Option<Uuid>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Return a voice id already attached to this speaker in the active call,
    /// if one exists. Prefer `diarized_speaker_id` when present because a
    /// single participant track can contain multiple diarized voices; otherwise
    /// fall back to the LiveKit speaker/participant id.
    fn get_transcript_voice_id_for_speaker<'a>(
        &self,
        call_id: &Uuid,
        speaker_id: &'a str,
        diarized_speaker_id: Option<&'a str>,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Get the profile picture URL for a user by their `MacroUserIdStr`.
    fn get_user_profile_picture<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Get the display name (first + last) for a user. Returns `None` if neither
    /// field is set or both are the sentinel "N/A".
    fn get_user_display_name<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Fetch a full [`CallRecord`] by call id. Looks in both the active
    /// `calls` table and the archived `call_records` table; returns `None`
    /// if neither has a matching row. The returned record includes the
    /// call's participants and transcript segments.
    fn get_call_record_by_call_id(
        &self,
        call_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallRecord>, Self::Err>> + Send;

    /// Batch-fetch lightweight previews for the given call ids.
    ///
    /// Returns one [`CallRecordPreview`] per deduplicated id in `call_ids`,
    /// in the order supplied. Ids that resolve to a row (in either `calls`
    /// or `call_records`) come back as [`CallRecordPreview::Exists`]; ids
    /// that match neither come back as [`CallRecordPreview::DoesNotExist`].
    /// No access checks are performed.
    ///
    /// `user_id` is used solely to resolve channel display names (e.g. the
    /// "other participant" in a DM) and is not used for authorization.
    fn batch_get_call_record_previews<'a>(
        &self,
        call_ids: &[Uuid],
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<CallRecordPreview>, Self::Err>> + Send;

    /// Fetch visible active and archived records, without transcripts. Status
    /// reflects the user's participation and current channel membership.
    /// Standalone calls require an individual user grant, never a group grant.
    /// Apply `filter`, order descending by `page`'s sort timestamp and call id,
    /// seek past `page.after`, and return at most `limit`.
    fn get_call_records_by_user<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
        limit: u32,
        filter: &LiteralTree<CallLiteral>,
        page: CallRecordPage,
    ) -> impl Future<Output = Result<Vec<CallRecord>, Self::Err>> + Send;

    /// Resolve the display name for a single channel.
    fn resolve_channel_name<'a>(
        &self,
        channel_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Resolve the display name of one channel as each of `viewer_ids` sees
    /// it, keyed by viewer.
    ///
    /// DM and unnamed private channels are named after the *other*
    /// participants, so the name differs per viewer; named channels resolve
    /// to the same name for everyone. Viewers are not authorized here. The
    /// map is empty when the channel does not exist.
    fn resolve_channel_name_for_viewers<'a>(
        &self,
        channel_id: &Uuid,
        viewer_ids: &[MacroUserIdStr<'a>],
    ) -> impl Future<Output = Result<HashMap<MacroUserIdStr<'static>, String>, Self::Err>> + Send;

    /// Delete a row from `call_records` by id. Participants, transcript
    /// segments and later sessions are removed via `ON DELETE CASCADE`. No-op
    /// if no row matches. Returns the deleted row's storage object keys, and
    /// its recording parts' files, so the caller can clean up the associated
    /// recording and preview objects.
    ///
    /// Refuses with [`CallError::Conflict`] while the call has a live session
    /// (a resumed scheduled meeting): its archive would bring the record back.
    fn delete_call_record(
        &self,
        call_record_id: &Uuid,
    ) -> impl Future<Output = Result<Option<DeletedCallRecordStorageKeys>, CallError>> + Send;

    /// Patches a call record (link/channel sharing, team sharing, display name)
    /// in one transaction.
    ///
    /// `args.team_share` is the creator-authorized command for a canonical
    /// team-share change on an archived call; the repository applies it
    /// atomically with the rest of the patch and rejects a team level that
    /// arrives without one. `args.live_share_with_team` instead sets the
    /// pending intent on an active call and conflicts if the call has been
    /// archived meanwhile.
    fn patch_call_record(
        &self,
        call_record_id: &Uuid,
        args: &EditCallRecordRepoArgs,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Apply a batch of per-diarized-speaker `custom_speaker` overrides to
    /// the archived `call_record_transcripts` rows for `call_record_id`.
    ///
    /// Each entry sets `custom_speaker` for every row in the call whose
    /// `diarized_speaker_id` matches; entries with `custom_speaker = None`
    /// clear the override. Rows whose `diarized_speaker_id` doesn't appear
    /// in `assignments` are left untouched. Empty `assignments` is a no-op.
    fn patch_call_transcript_custom_speakers(
        &self,
        call_record_id: &Uuid,
        assignments: &[CustomSpeakerAssignment],
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Fetch archived transcript rows directly from `call_record_transcripts`.
    ///
    /// Unlike [`get_call_record_by_call_id`](Self::get_call_record_by_call_id),
    /// this never consults active call transcript rows and does not collapse
    /// `custom_speaker` over `speaker_id`; callers get the raw archived row.
    fn get_enhanced_call_record_transcripts(
        &self,
        call_record_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<EnrichedCallTranscript>, Self::Err>> + Send;

    /// Overwrite `custom_speaker` for archived transcript rows by row id.
    ///
    /// Each tuple is `(call_record_transcripts.id, custom_speaker)`. Unknown
    /// transcript ids are ignored by the database update. Empty assignment
    /// vectors are a no-op.
    fn overwrite_custom_speakers(
        &self,
        assignments: Vec<(Uuid, String)>,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// Stable `(macro_user_id, voice_id)` pairs inferred from a finished
    /// call's archived transcripts. A speaker is returned only when every
    /// transcript row for that `speaker_id` has the same non-NULL
    /// `diarized_speaker_id`; all distinct non-NULL `voice_id`s observed on
    /// those rows are returned. The `speaker_id` is resolved through the
    /// canonical `User` row to get the `macro_user.id` used by
    /// `macro_user_voice`.
    fn get_stable_speaker_voices_for_call_record(
        &self,
        call_record_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<(Uuid, Uuid)>, Self::Err>> + Send;

    /// Persist the AI-generated summary text on the archived call record, if
    /// the record still ends at `ended_at`: the summary describes the record
    /// as it was then.
    ///
    /// Tolerates unknown `call_id` (no row matches): the summarization flow
    /// can race with the record being deleted, so this is an idempotent no-op
    /// when the target row is gone. A resumed scheduled meeting's later
    /// session moves `ended_at` when it merges, so a summary of the earlier
    /// sessions finishing after that is not written either. Returns whether a
    /// row was updated.
    fn insert_call_summary(
        &self,
        call_id: &Uuid,
        ended_at: DateTime<Utc>,
        summary: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;

    /// Set `call_records.custom_name = $name` only when the existing value is
    /// `NULL`. Used by the AI auto-naming flow so a user-set custom name is
    /// never overwritten. Returns whether the conditional update persisted
    /// the name; returns `false` if no row matches or the column is populated.
    fn set_custom_name_if_null(
        &self,
        call_id: &Uuid,
        name: &str,
    ) -> impl Future<Output = Result<bool, Self::Err>> + Send;
}

/// Limit call creation by authenticated account before ringing others.
pub trait CallStartLimiter: Send + Sync {
    /// Consume one start attempt.
    fn check<'a>(
        &'a self,
        user_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<(), CallError>> + Send + 'a>>;
}

/// A recording returned as a sequence of byte chunks.
pub struct RecordingDownload {
    /// MIME type of the stored recording.
    pub content_type: String,
    /// Size of the stored recording in bytes.
    pub content_length: u64,
    /// Bytes streamed from storage, without loading the full recording.
    pub chunks: BoxStream<'static, anyhow::Result<Vec<u8>>>,
}

/// Storage port for reading, signing and deleting recording objects.
pub trait RecordingStorage: Send + Sync + 'static {
    /// Open a recording for streaming. Returns `None` if the object is absent.
    fn open_recording(
        &self,
        recording_key: &str,
    ) -> impl Future<Output = anyhow::Result<Option<RecordingDownload>>> + Send;

    /// Generate a storage- or distribution-signed GET URL for a recording key.
    ///
    /// The key is in `UUID/TIMESTAMP.ext` format. Implementations must
    /// prepend the appropriate prefix (e.g. `calls/`) when constructing
    /// the full object key.
    fn presign_recording_url(
        &self,
        recording_key: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Generate a storage- or distribution-signed GET URL for a preview key.
    ///
    /// The preview key/path is stored as a full storage object key, for example
    /// `calls/{room}/{recording_stem}/PREVIEW.jpg`.
    fn presign_recording_preview_url(
        &self,
        preview_key: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Delete the recording object identified by `recording_key`.
    ///
    /// Implementations must apply the same prefix as
    /// [`presign_recording_url`](Self::presign_recording_url). Should be
    /// idempotent — succeed if the key no longer exists.
    fn delete_recording(
        &self,
        recording_key: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Delete the stored preview image object identified by `preview_key`.
    ///
    /// The preview key/path is stored as a full S3 object key. This operation
    /// should be idempotent — succeed if the key no longer exists.
    fn delete_recording_preview(
        &self,
        preview_key: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}

impl<T: RecordingStorage> RecordingStorage for Option<T> {
    async fn open_recording(
        &self,
        recording_key: &str,
    ) -> anyhow::Result<Option<RecordingDownload>> {
        match self {
            Some(inner) => inner.open_recording(recording_key).await,
            None => anyhow::bail!("recording storage not configured"),
        }
    }

    async fn presign_recording_url(&self, recording_key: &str) -> anyhow::Result<String> {
        match self {
            Some(inner) => inner.presign_recording_url(recording_key).await,
            None => anyhow::bail!("recording storage not configured"),
        }
    }

    async fn presign_recording_preview_url(&self, preview_key: &str) -> anyhow::Result<String> {
        match self {
            Some(inner) => inner.presign_recording_preview_url(preview_key).await,
            None => anyhow::bail!("recording storage not configured"),
        }
    }

    async fn delete_recording(&self, recording_key: &str) -> anyhow::Result<()> {
        match self {
            Some(inner) => inner.delete_recording(recording_key).await,
            None => anyhow::bail!("recording storage not configured"),
        }
    }

    async fn delete_recording_preview(&self, preview_key: &str) -> anyhow::Result<()> {
        match self {
            Some(inner) => inner.delete_recording_preview(preview_key).await,
            None => anyhow::bail!("recording storage not configured"),
        }
    }
}

/// Summarizer port for generating an AI summary of a finished call.
///
/// Implementations are expected to produce a natural-language summary of
/// the call given its finalized transcript. The returned [`String`] is the
/// summary text that will be persisted on the corresponding `call_records`
/// row (see the `insert_call_summary` repository operation).
#[cfg_attr(test, mockall::automock(type Err = anyhow::Error;))]
pub trait CallSummarizer: Send + Sync + 'static {
    /// The error type returned by summarization operations.
    type Err: Into<anyhow::Error> + Send + Debug;

    /// Produce a summary for the call identified by `call_id` using the
    /// supplied finalized `transcript` segments. The segments are expected
    /// to be ordered by `sequence_num` ascending (matching what is stored
    /// in a [`CallRecord`]).
    ///
    /// Returns `Ok(None)` when the transcript has no substantive content to
    /// summarize (empty, silence, fragmented/incoherent speech). Callers
    /// must treat `None` as "do not persist a summary" — writing a
    /// placeholder "transcript is uninformative" line is exactly the
    /// behavior this is meant to avoid.
    fn summarize_call(
        &self,
        call_id: &Uuid,
        transcript: Vec<CallRecordTranscriptSegment>,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Produce a short display name for the call from its already-generated
    /// summary. Used by the auto-name flow only when the call has no
    /// user-supplied `custom_name` yet.
    ///
    /// Returns `Ok(None)` when the summary has no substantive content
    /// (silence, test call, accidental recording) so the caller can leave
    /// the existing `custom_name` untouched rather than persisting a
    /// generic placeholder.
    fn generate_call_name(
        &self,
        call_id: &Uuid,
        summary: &str,
    ) -> impl Future<Output = Result<Option<String>, Self::Err>> + Send;

    /// Generate row-level `custom_speaker` assignments for archived transcript
    /// rows from the full archived transcript data and a candidate speaker set.
    ///
    /// Implementations should return an empty vector when no confident
    /// attribution can be made. Callers persist non-empty results with
    /// [`CallRepository::overwrite_custom_speakers`].
    fn generate_custom_speakers(
        &self,
        transcript: Vec<EnrichedCallTranscript>,
        candidate_speakers: Vec<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<Vec<CallTranscriptCustomSpeakerResult>, Self::Err>> + Send;
}

/// RTC client port for interacting with the real-time communication service (e.g., LiveKit).
#[cfg_attr(test, mockall::automock)]
pub trait CallRtcClient: Send + Sync + 'static {
    /// Create a new RTC room with the given name.
    fn create_room(&self, room_name: &str) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Reserve an empty room for setup, expiring automatically without participants.
    fn prepare_room(&self, room_name: &str) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Delete an RTC room. Deleting a room that no longer exists succeeds.
    fn delete_room(&self, room_name: &str) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Every RTC room that currently exists.
    fn list_rooms(&self) -> impl Future<Output = anyhow::Result<Vec<RtcRoom>>> + Send;

    /// Read connected identities and names without joining the room.
    fn list_meeting_participants(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<MeetingRtcParticipant>>>> + Send;

    /// Full live room roster with media state.
    fn list_live_participants(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<LiveCallParticipant>>>> + Send;

    /// Generate an access token for a participant to join a room.
    fn generate_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Mint a room token with a display name for a person.
    fn generate_named_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
        name: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Mint a token for a program, identifying its client in RTC attributes.
    fn generate_program_token<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
        program: &str,
        name: Option<String>,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Mint a room token for a bot without treating it as a user.
    fn generate_bot_token(
        &self,
        room_name: &str,
        bot_id: bot_id::BotId,
        name: Option<String>,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Mint a room-scoped token for a validated non-account guest.
    fn generate_guest_token(
        &self,
        room_name: &str,
        guest_id: GuestId,
        display_name: &str,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;
    /// Remove a validated non-account guest from a room.
    fn remove_guest(
        &self,
        room_name: &str,
        guest_id: GuestId,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
    /// Remove a bot from a room.
    fn remove_bot(
        &self,
        room_name: &str,
        bot_id: bot_id::BotId,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Build VoIP payloads for native incoming-call delivery.
    fn build_voip_push_payloads<'a>(
        &self,
        request: VoipPushPayloadRequest<'a>,
    ) -> impl Future<Output = Vec<(MacroUserIdStr<'static>, VoipPushPayload)>> + Send;

    /// Remove a participant from a room.
    fn remove_participant<'a>(
        &self,
        room_name: &str,
        participant_identity: MacroUserIdStr<'a>,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// RTC identities connected to a room right now, or `None` when the room
    /// no longer exists.
    fn list_participant_identities(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<Option<Vec<String>>>> + Send;

    /// Start a room composite egress (recording). Returns the egress ID.
    fn start_room_composite_egress(
        &self,
        room_name: &str,
        s3_config: &EgressS3Config,
    ) -> impl Future<Output = anyhow::Result<String>> + Send;

    /// Stop an active egress by ID.
    fn stop_egress(&self, egress_id: &str) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Validate a webhook signature and parse the event from the raw body.
    fn receive_webhook(&self, body: &str, auth_token: &str) -> Result<CallWebhookEvent, CallError>;

    /// Verify an access token minted by this deployment (see
    /// [`generate_token`](Self::generate_token)) and return its identity and
    /// room grant. Used to authenticate ring-status polling from native
    /// clients, which present the token delivered in their VoIP push payload.
    fn verify_access_token(&self, token: &str) -> anyhow::Result<VerifiedRingToken>;

    /// Dispatch the transcription agent to a room (best-effort).
    ///
    /// Returns `Ok(())` if dispatch succeeded or if no agent is configured.
    fn dispatch_transcription_agent(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Take the transcription agent out of a room for good: cancel its
    /// dispatch, so it isn't started again, and disconnect the agents it
    /// started. A room with no agent is already done.
    fn stop_transcription(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Tell everyone connected to a room, and whoever connects later, that
    /// its recording stopped, and whether it stopped because a resume
    /// failed, which the owner's client tells them.
    fn announce_recording_stopped(
        &self,
        room_name: &str,
        resume_failed: bool,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Tell everyone connected to a room, and whoever connects later, that
    /// its recording stopped and everything recorded so far was discarded.
    fn announce_recording_discarded(
        &self,
        room_name: &str,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;

    /// Tell everyone connected to a room, and whoever connects later, that
    /// its recording resumed, and whether those who never agreed to be
    /// recorded must agree again before anything of theirs is published.
    fn announce_recording_resumed(
        &self,
        room_name: &str,
        consent_required: bool,
    ) -> impl Future<Output = anyhow::Result<()>> + Send;
}

/// Service interface for call operations.
#[cfg_attr(test, mockall::automock)]
pub trait CallService: Send + Sync + 'static {
    /// The actor's recording choices for the calls they own.
    fn get_recording_settings<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<CallRecordingSettings, CallError>> + Send;
    /// Save the actor's recording choices for calls they start from now on.
    /// Calls already running keep the choices they started with.
    fn set_recording_settings<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        settings: CallRecordingSettings,
    ) -> impl Future<Output = Result<CallRecordingSettings, CallError>> + Send;
    /// Stop recording and transcribing a live call the actor owns, for the
    /// rest of the call. What was recorded so far is kept. Stopping again
    /// answers with the first stop.
    fn stop_call_recording<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        call_id: Uuid,
    ) -> impl Future<Output = Result<CallRecordingStopped, CallError>> + Send;
    /// Stop recording and transcribing a live call the actor owns, and delete
    /// everything recorded and transcribed so far. The owner may resume it
    /// afterwards, from then on. Discarding again answers with the first
    /// discard and redoes its steps.
    fn discard_call_recording<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        call_id: Uuid,
    ) -> impl Future<Output = Result<CallRecordingDiscarded, CallError>> + Send;
    /// Resume recording and transcribing a live call the actor owns, after
    /// they stopped it, from now on in a new part. Resuming again answers
    /// with the same resume.
    fn resume_call_recording<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        call_id: Uuid,
    ) -> impl Future<Output = Result<CallRecordingResumed, CallError>> + Send;
    /// Whether explicit programmatic call routes are enabled for this caller.
    fn programmatic_calls_enabled<'a>(
        &self,
        caller: MacroUserIdStr<'a>,
    ) -> impl Future<Output = bool> + Send;
    /// Reserve an empty room without creating a call, recording, or inviting anyone.
    fn prepare_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<MeetingPreparation, CallError>> + Send;
    /// Cancel only the actor's unused preparation; safe against concurrent activation.
    fn cancel_meeting_preparation<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        id: Uuid,
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Create an invitation without starting media.
    fn create_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        request: CreateMeetingRequest,
    ) -> impl Future<Output = Result<Meeting, CallError>> + Send;
    /// Send a direct call invitation, restricted to the meeting owner.
    fn invite_to_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        token: MeetingToken,
        email: String,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Return whether the actor owns the standalone meeting and can invite teammates.
    fn get_meeting_invite_permissions<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        token: MeetingToken,
    ) -> impl Future<Output = Result<MeetingInvitePermissions, CallError>> + Send;

    /// Ring selected registered teammates in a live session, authorized by meeting ownership.
    /// Inviting does not create an RTC room or join the caller to the meeting.
    fn invite_users_to_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        token: MeetingToken,
        request: InviteMeetingUsersRequest,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// List the actor's uncancelled meetings.
    fn list_meetings<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<Meeting>, CallError>> + Send;
    /// List active quick calls owned, attended, or invited to by the authenticated actor.
    fn list_active_meetings<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<Vec<ActiveMeeting>, CallError>> + Send;
    /// Update a meeting owned by the actor.
    fn update_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        meeting_id: &Uuid,
        request: UpdateMeetingRequest,
    ) -> impl Future<Output = Result<Meeting, CallError>> + Send;
    /// Cancel an invitation owned by the actor.
    fn cancel_meeting<'a>(
        &self,
        actor: MacroUserIdStr<'a>,
        meeting_id: &Uuid,
    ) -> impl Future<Output = Result<(), CallError>> + Send;
    /// Create or retrieve a live call's invitation from an authorized receipt.
    fn share_call(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<Meeting, CallError>> + Send;
    /// Resolve public meeting metadata from a validated capability.
    fn get_meeting(
        &self,
        token: MeetingToken,
    ) -> impl Future<Output = Result<Meeting, CallError>> + Send;
    /// Preview connected people using the invitation; channel links require sign-in.
    fn get_meeting_participants<'a>(
        &self,
        token: MeetingToken,
        actor: Option<MacroUserIdStr<'a>>,
    ) -> impl Future<Output = Result<MeetingParticipants, CallError>> + Send;

    /// Join using an authenticated Macro identity.
    fn join_meeting<'a>(
        &self,
        token: MeetingToken,
        actor: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;
    /// Join with an explicit policy for other calls and RTC connections.
    fn join_meeting_with_options<'a>(
        &self,
        token: MeetingToken,
        actor: MacroUserIdStr<'a>,
        request: JoinCallRequest,
        credential_is_program: bool,
        agent_attributed: bool,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;
    /// Join as a non-account guest with a server-generated identity.
    fn join_meeting_guest(
        &self,
        token: MeetingToken,
        request: GuestJoinRequest,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;
    /// Leave exactly the room/identity authorized by the RTC token and invitation.
    fn leave_meeting(
        &self,
        token: MeetingToken,
        bearer: &str,
    ) -> impl Future<Output = Result<LeaveCallResponse, CallError>> + Send;

    /// Validate an internal call token (e.g. from the `x-macro-internal-call` header).
    fn validate_internal_call(&self, token: &str) -> bool;

    /// Check if an active call exists for a channel.
    /// Returns the call info if active, or `None` if no call exists.
    fn check_active_call(
        &self,
        channel_id: &Uuid,
    ) -> impl Future<Output = Result<Option<CallActiveResponse>, CallError>> + Send;

    /// Backstop for missed `participant_left` webhooks: marks participants
    /// and guests no longer connected to their RTC room as left, and archives
    /// calls that leaves empty. One call's failure does not stop the rest.
    /// Then deletes RTC rooms that stale tokens recreated for archived calls.
    fn reconcile_stale_calls(&self) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Delete, a batch at a time, the stored files of discarded recordings
    /// whose delete has not succeeded yet, so none outlives a failed delete.
    fn sweep_discarded_recording_files(&self)
    -> impl Future<Output = Result<(), CallError>> + Send;

    /// List all active calls in channels the user is an active member of,
    /// newest first. Calls with no active participants are excluded.
    fn get_active_calls<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<ActiveCallsResponse, CallError>> + Send;

    /// Get or create a call in a channel. If a call already exists, joins it;
    /// otherwise creates a new one. Always returns a join token.
    fn get_or_create_call<'a>(
        &self,
        channel_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;

    /// Explicit start or join of a channel call.
    fn start_call<'a>(
        &self,
        channel_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
        request: JoinCallRequest,
        credential_is_program: bool,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;

    /// Join an existing live call without creating one.
    fn join_call<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
        request: JoinCallRequest,
        credential_is_program: bool,
    ) -> impl Future<Output = Result<CallTokenResponse, CallError>> + Send;

    /// Leave only this call, never a newer call in the same channel.
    fn leave_call<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<LeaveCallResponse, CallError>> + Send;

    /// Ring state for an authenticated account.
    fn get_call_ring_state<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<RingStatusResponse, CallError>> + Send;

    /// All live calls this account may join.
    fn get_live_calls<'a>(
        &self,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<LiveCallsResponse, CallError>> + Send;

    /// Connected people in a live call, with the same access as join.
    fn get_call_participants<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<LiveCallParticipantsResponse, CallError>> + Send;

    /// Leave or end a call. Removes the user; if last participant, also deletes the room and call.
    fn leave_or_end_call<'a>(
        &self,
        channel_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<LeaveCallResponse, CallError>> + Send;

    /// Decline a specific active call for this user without joining it.
    ///
    /// Records the decline and notifies the user's other connected clients
    /// (`call_declined`) so they stop ringing; the call itself keeps going
    /// for everyone else. Bound to `call_id` so a stale ring for a replaced
    /// call cannot decline the channel's newer active call. Returns
    /// [`CallError::NotFound`] when that call is no longer active.
    fn decline_call<'a>(
        &self,
        call_id: &Uuid,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Decline a ringing call from a native client, authenticated like
    /// [`Self::get_ring_status`] with the RTC access token from its VoIP push
    /// payload. Has the same effect as [`Self::decline_call`] for the token's
    /// identity. Returns [`CallError::Auth`] when the token is invalid or
    /// carries no room grant, and [`CallError::NotFound`] when the room's
    /// active call is not the one being declined.
    fn decline_ring(
        &self,
        call_id: &Uuid,
        bearer_token: &str,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Report the per-user ring status for a call. The caller authenticates
    /// with the RTC access token delivered in its VoIP push payload; the
    /// token's identity determines whose participation is checked. Returns
    /// [`CallError::Auth`] when the token is invalid or carries no room grant.
    fn get_ring_status(
        &self,
        call_id: &Uuid,
        bearer_token: &str,
    ) -> impl Future<Output = Result<RingStatusResponse, CallError>> + Send;

    /// Validate and process a raw webhook event from the RTC provider.
    fn process_webhook_event(
        &self,
        body: &str,
        auth_token: &str,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Ingest a transcript segment from the LiveKit Agent STT pipeline.
    fn ingest_transcript_segment(
        &self,
        room_name: &Uuid,
        segment: TranscriptSegmentRequest,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Fetch the [`CallRecord`] for a call the caller has channel-member access to.
    ///
    /// Authorization is carried in the receipt produced by
    /// `CallAccessLevelExtractor`; the entity on the receipt must be
    /// `EntityType::Call` and its `entity_id` must be the call's UUID.
    fn get_call_record(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<CallRecord, CallError>> + Send;

    /// Stream a recording after checking the same access as the call record:
    /// one part of a recording that was stopped and resumed, or its first.
    fn get_call_recording(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
        part: Option<i16>,
    ) -> impl Future<Output = Result<RecordingDownload, CallError>> + Send;

    /// Delete a [`CallRecord`] the caller has channel-member access to.
    ///
    /// Authorization is carried in the receipt produced by
    /// `CallAccessLevelExtractor`; the entity on the receipt must be
    /// `EntityType::Call` and its `entity_id` must be the call's UUID.
    /// Only `call_records` rows are affected — active calls in the `calls`
    /// table are untouched, and a call with a live session (including a
    /// resumed scheduled meeting) is refused with [`CallError::Conflict`].
    /// Idempotent.
    fn delete_call_record(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Edit a [`CallRecord`] with the receipt's Edit access. Team sharing
    /// (`sharePermission.teamShareAccessLevel` or legacy `shareWithTeam`) accepts
    /// only `view`: any Edit caller may set the live intent, but only the persisted
    /// creator may change archived sharing. Standalone calls may clear existing
    /// team intent or grants but cannot enable them.
    fn edit_call_record(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: EditCallRecordRequest,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Toggle live `share_with_team` intent and return its new value. The receipt
    /// must authorize `EntityType::Call` with the call UUID as its `entity_id`.
    /// Intent becomes canonical sharing on archive; archived calls return
    /// [`CallError::Conflict`]. Standalone calls may only clear enabled intent.
    fn toggle_share_with_team(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
    ) -> impl Future<Output = Result<bool, CallError>> + Send;

    /// Apply per-diarized-speaker `custom_speaker` overrides to a call's
    /// transcript. Authorization is carried in the receipt; the entity must
    /// be `EntityType::Call` and its `entity_id` must be the call's UUID.
    /// Each `custom_speaker` (when `Some`) must parse as a `MacroUserId`;
    /// otherwise the request is rejected with [`CallError::InvalidRequest`].
    fn edit_call_transcript(
        &self,
        receipt: EntityAccessReceipt<EditAccessLevel>,
        request: EditCallTranscriptRequest,
    ) -> impl Future<Output = Result<(), CallError>> + Send;

    /// Batch-fetch lightweight previews for a list of call ids.
    ///
    /// Mirrors the `POST /documents/preview` endpoint in
    /// `document_storage_service`: no per-id access checks, duplicate ids
    /// are deduplicated, and the response preserves the deduplicated input
    /// order. `user_id` is passed through to the repository solely for
    /// channel-name resolution.
    fn get_batch_call_record_previews<'a>(
        &self,
        request: GetBatchCallRecordPreviewRequest,
        user_id: MacroUserIdStr<'a>,
    ) -> impl Future<Output = Result<GetBatchCallRecordPreviewResponse, CallError>> + Send;

    /// Generate and persist an AI summary for a finished call.
    ///
    /// Loads the [`CallRecord`] for `call_id`, passes its finalized transcript
    /// to the configured [`CallSummarizer`], and persists the resulting
    /// summary via [`CallRepository::insert_call_summary`]. If no summarizer
    /// is configured, this is a no-op. Missing records (e.g. deleted mid-flow),
    /// a resumed scheduled meeting that is live again (its next session's
    /// archive summarizes the whole call) and empty transcripts are also
    /// no-ops — no AI call is made in those cases. A summary is persisted only
    /// if the record still ends where it did when read.
    fn summarize_call(&self, call_id: &Uuid) -> impl Future<Output = Result<(), CallError>> + Send;

    /// List the voice ids currently enrolled for `macro_user_id`.
    fn get_user_voices(
        &self,
        macro_user_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<Uuid>, CallError>> + Send;

    /// Enroll a new voice embedding for `macro_user_id`. Inserts a row into
    /// the `voice` table and links it to the user via `macro_user_voice`.
    /// Returns the new `voice.id`.
    fn set_user_voice(
        &self,
        macro_user_id: &Uuid,
        embedding: &[f32],
    ) -> impl Future<Output = Result<Uuid, CallError>> + Send;
}

/// Lightweight read-only port for querying call records in Soup.
///
/// This trait is intentionally separate from [`CallService`] — Soup only
/// needs a read-only list of recent call records, not the full call
/// management API.
pub trait CallRecordQueryService: Send + Sync + 'static {
    /// Fetch the most recent call records visible to the user, ordered by
    /// `started_at` descending. Transcript data is excluded, and status is
    /// computed relative to the requesting user. Standalone Macro calls (no
    /// channel, not imported) require an individual user grant; group grants do
    /// not make them discoverable. Imported calls, like channel calls, are
    /// listed through any grant.
    fn get_user_call_records(
        &self,
        req: GetCallRecordsRequest,
    ) -> impl Future<Output = Result<Vec<CallRecord>, CallError>> + Send;

    /// The people on an archived call record: its Macro participants, the
    /// owner of its meeting link, and the invitees of the calendar event
    /// carrying that link. Empty when the record does not exist.
    fn get_call_record_people(
        &self,
        call_record_id: Uuid,
    ) -> impl Future<Output = Result<CallPeople, CallError>> + Send;
}

/// Read-only port for one call record under its reader's access, for services
/// that react to calls rather than manage them.
pub trait CallRecordReader: Send + Sync + 'static {
    /// The record the receipt authorizes, with its participants, guests and
    /// transcript, and its channel named as the receipt's user sees it. The
    /// receipt must be for `EntityType::Call`, keyed by the call's UUID.
    /// Returns [`CallError::NotFound`] once the record is gone.
    fn get_call_record(
        &self,
        receipt: EntityAccessReceipt<ViewAccessLevel>,
    ) -> impl Future<Output = Result<CallRecord, CallError>> + Send;
}

/// No-op implementation of [`CallRecordQueryService`] for services
/// that do not have call infrastructure.
pub struct NoOpCallRecordQueryService;

impl CallRecordQueryService for NoOpCallRecordQueryService {
    /// Always returns an empty list.
    async fn get_user_call_records(
        &self,
        _req: GetCallRecordsRequest,
    ) -> Result<Vec<CallRecord>, CallError> {
        Ok(Vec::new())
    }

    /// Always returns no people.
    async fn get_call_record_people(&self, _call_record_id: Uuid) -> Result<CallPeople, CallError> {
        Ok(CallPeople::default())
    }
}

/// Repository port for persisting speaker voice embeddings and their
/// association with macro users.
///
/// `voice` stores a row per distinct speaker fingerprint (a `vector(N)`
/// embedding produced by the LiveKit agent's speaker-embedding model).
/// `macro_user_voice` is a many-to-many join linking enrolled users to
/// the voice rows that identify them.
#[cfg_attr(test, mockall::automock(type Err = anyhow::Error;))]
pub trait VoiceRepository: Send + Sync + 'static {
    /// The error type returned by repository operations.
    type Err: Into<anyhow::Error> + Send + Debug;

    /// Return the id for the supplied voice embedding.
    ///
    /// Implementations may reuse an existing nearby embedding instead of
    /// inserting a new row, so repeated transcript segments from the same
    /// speaker resolve to the same `voice.id`. A row inserted for transcript
    /// ingest keeps `source`, so discarding that speech deletes it.
    fn upsert_voice(
        &self,
        embedding: &[f32],
        source: Option<VoiceSource>,
    ) -> impl Future<Output = Result<Uuid, Self::Err>> + Send;

    /// Link a `voice` row to a macro user. Idempotent on the composite
    /// primary key `(macro_user_id, voice_id)`.
    fn link_user_voice(
        &self,
        macro_user_id: &Uuid,
        voice_id: &Uuid,
    ) -> impl Future<Output = Result<(), Self::Err>> + Send;

    /// All voice ids currently linked to a macro user.
    fn get_user_voices(
        &self,
        macro_user_id: &Uuid,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Err>> + Send;

    /// Resolve a `voice_id` back to its linked macro user, if any. Uses the
    /// `macro_user_voice` join — does not perform similarity search.
    fn find_user_by_voice(
        &self,
        voice_id: &Uuid,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Find the macro user whose enrolled voice embedding is closest to
    /// `embedding`, provided the cosine distance is `<= threshold`. Returns
    /// `None` when no enrolled voice is within the threshold.
    fn find_nearest_user(
        &self,
        embedding: &[f32],
        threshold: f32,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;

    /// Same as [`Self::find_nearest_user`] but looks the embedding up by
    /// `voice_id` in the `voice` table first, so callers that already have a
    /// persisted voice id don't need to re-load embeddings client-side.
    fn find_nearest_user_for_voice(
        &self,
        voice_id: &Uuid,
        threshold: f32,
    ) -> impl Future<Output = Result<Option<Uuid>, Self::Err>> + Send;
}

/// No-op [`VoiceRepository`] used as the default for services that do not
/// have speaker-identification wired up. All operations are no-ops or
/// return `None`/empty results.
#[derive(Default, Clone, Copy)]
pub struct NoOpVoiceRepository;

impl VoiceRepository for NoOpVoiceRepository {
    type Err = anyhow::Error;

    async fn upsert_voice(
        &self,
        _embedding: &[f32],
        _source: Option<VoiceSource>,
    ) -> Result<Uuid, Self::Err> {
        anyhow::bail!("voice repository not configured");
    }

    async fn link_user_voice(
        &self,
        _macro_user_id: &Uuid,
        _voice_id: &Uuid,
    ) -> Result<(), Self::Err> {
        Ok(())
    }

    async fn get_user_voices(&self, _macro_user_id: &Uuid) -> Result<Vec<Uuid>, Self::Err> {
        Ok(Vec::new())
    }

    async fn find_user_by_voice(&self, _voice_id: &Uuid) -> Result<Option<Uuid>, Self::Err> {
        Ok(None)
    }

    async fn find_nearest_user(
        &self,
        _embedding: &[f32],
        _threshold: f32,
    ) -> Result<Option<Uuid>, Self::Err> {
        Ok(None)
    }

    async fn find_nearest_user_for_voice(
        &self,
        _voice_id: &Uuid,
        _threshold: f32,
    ) -> Result<Option<Uuid>, Self::Err> {
        Ok(None)
    }
}

/// Per-caller availability of explicit programmatic call routes.
#[async_trait::async_trait]
pub trait ProgrammaticCallGate: Send + Sync + 'static {
    /// Return false when the flag is disabled or unavailable.
    async fn enabled_for(&self, caller: MacroUserIdStr<'_>) -> bool;
}

/// Creates the channel thread a new channel call discusses in.
#[async_trait::async_trait]
pub trait ChannelThreads: Send + Sync + 'static {
    /// Create the call's thread root, once.
    async fn ensure_root(&self, call_id: Uuid) -> Result<(), rootcause::Report>;
}
