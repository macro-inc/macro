# call

## What it is

Part of Calls: Macro's video/audio call management (hexagonal), using
LiveKit as the RTC backend — call lifecycle, LiveKit rooms, recordings, and
in-call chat.

## Start here

- `src/domain/service.rs` + `src/domain/models.rs`: call lifecycle policy.
- `src/domain/service.rs`: programmatic start/join policy, per-call leave,
  join access, and program-only expiry. Keep these decisions out of HTTP handlers.
- `src/domain/service/guest_chat.rs`: active guest authorization for the shared
  call discussion; message storage and delivery belong to `messages`.
- `src/domain/meetings.rs`: scheduled-meeting ↔ call association (used by
  `calendar_events`/`calendar_scheduling` meeting links), and
  `Meeting::resumes_call`: when a rejoin continues the meeting's ended call.
- `src/domain/notification_events.rs`: public call event contract for
  access-checked webhook and stream subscribers.
- `src/inbound/axum_router.rs`, `src/inbound/stale_call_sweeper.rs`: HTTP routes
  and the sweeper that ends abandoned calls and deletes orphaned RTC rooms
  (`src/domain/service/orphan_rooms.rs`).
- `src/outbound/livekit_rtc_client.rs`: LiveKit adapter.
- `src/outbound/programmatic_calls.rs`: per-caller server flag for explicit
  start and leave, and nonhuman join-by-ID requests. Human sessions can join
  existing calls by ID while the flag is disabled; legacy GET remains available.
- `src/outbound/pg_call_repo.rs`, `src/outbound/pg_voice_repo.rs`: Postgres.
- `src/outbound/pg_call_repo/call_list.rs` (+ `call_list/page.sql`,
  `call_list/people.sql`): the call list behind Soup's call views and CRM
  Calls tabs, read from the viewer's grants outward.
- `src/outbound/pg_call_repo/lifecycle.rs`: atomic empty and program-only
  archival checks; the latter uses the last human departure and a 60-second grace.
  Archival names the session's room, and a resumed meeting's later session
  merges into its record (`call_record_sessions`, summed talk time,
  transcript numbered on).
- `src/outbound/pg_call_repo/meetings.rs`: meeting joins allocate a session:
  join the live one, start a call, or resume the meeting's ended call in a new
  room (`MeetingCallAllocation`).
- `src/outbound/ai_call_summarizer.rs`, `src/outbound/s3_recording_storage.rs`:
  call recording/summarization.
- `src/domain/service/recording.rs`: the owner's recording settings, the gate
  on the recorder and transcription agent, what each join response says
  about the recording (`recording_enabled`, and `consent_required`, which is
  never set for the owner), and the owner stopping, discarding and resuming a
  live call's recording (`stop_recording`, `discard_recording`,
  `resume_recording`).
- `src/outbound/pg_call_repo/recording.rs`: recording settings, stop, discard
  and resume writes, their hold (`claim_recording_change`), and the recording
  parts (`call_recording_parts`).
- Recording downloads use the call record's view-access receipt and stream S3 chunks through `RecordingStorage`; `?part=N` reads one part of a recording that was stopped and resumed, or of a resumed scheduled meeting.

## Scope

- Owns: call creation/ringing/join lifecycle, LiveKit room management, call
  recordings, and persistent in-call chat.
- Not here: channel messages and threads outside calls → `crates/channels`;
  calendar meeting scheduling → `crates/calendar_events`, `crates/calendar_scheduling`.

## Boundaries

- Depends on: `channels` (feature `outbound`), `agent`/`ai_usage` (call summarization),
  `entity_access_db_utils`, `livekit-api`/`livekit-protocol`.
- Used by: `memory`, `ai_tools`, `models_soup`, `agent_trigger`, `crm`, `soup`,
  `calendar_events` (meeting links).

## Recipes

- Add a call event/activity: `src/domain/activity.rs` → `src/domain/events.rs`
  → `src/outbound/pg_call_repo.rs`.
- Add a public call notification: `src/domain/notification_events.rs` →
  `src/domain/service.rs` or its meeting/channel submodule → `crates/webhook`.
- Change ringing/decline behavior: `src/domain/service.rs` → `src/inbound/axum_router.rs`.
- Add an AI tool over calls: `src/inbound/toolset.rs` (feature `ai_tools`).

## Checks

- `cargo test -p call` (`SQLX_OFFLINE` unset).
- `just -f crates/call/justfile check` for an all-features compile check.

## Gotchas

- `GET /call/record/{id}` leaves out the presigned `recordingUrl` and `recordingPreviewUrl` for a program (`is_program_run`): they are bearer secrets for as long as they last. A program reads the bytes through `GET /call/record/{id}/recording` (`?part=N` for a later recording part).
- `POST /call/record/{id}/link` refuses an agent's program or a bot (`refuse_program_link`, 403): a new meeting link lets anyone holding it join as a guest. Meeting responses still carry `shareToken`, because the SDK keys meetings on it and it grants only a guest join.
- A call's discussion is stored in `call_entities.discussion` when it is created, and can't be
  inferred from `channel_id`: past channel calls keep `call_chat`. See
  `docs/design/call-chat-in-channel.md`.
- A call id lives in exactly one of `calls`, `call_records`, or an imported
  `call_entities` row: archiving moves it in one transaction. The exception is
  a resumed scheduled meeting: while it is live again its id is in `calls`
  (the live session) and `call_records` (the earlier sessions), and the live
  row must win every read (the call list's lateral lookup tries `calls`
  first). A reader that checks `call_records` first shows a live call as ended. `call_entities.ended_at` keeps the previous end meanwhile.
  Background work that reads the record after an archive (summarization) skips
  a record that reads as live, and writes only if `ended_at` hasn't moved
  (`insert_call_summary` takes it): a merge moves it.
- A scheduled meeting rejoined through its link before `scheduled_end`, after
  a call that ended inside its slot (from 15 minutes before
  `scheduled_start`), resumes that call: the same id in a new room, one
  history entry of several sessions. The empty room is still torn down; never
  keep one alive. Instant meetings, channel links, channel and DM calls never
  resume. A resume publishes the session's notifications but not a second
  `call.started`; each session's end publishes `call.record_archived`.
- The record's own room and media columns describe its first session; each
  later session is a `call_record_sessions` row keyed by its room, and its
  recording is a recording part. A resume carries the record's
  `recording_enabled` and an owner's stop that was never undone; when the
  call was still recording, it makes the earlier recording part 0 (if the
  call has no parts yet) and opens the next part, starting at the session's
  `calls.created_at`, which the session's recorder attaches to
  (`attach_meeting_recording`). Late writers (recording attach, egress
  webhooks, transcript ingest) find their session by room or egress, never by
  call id alone. Deleting a record is refused (409) while its call is live again.
- Publish viewer-scoped attendance after a successful participant write. Share
  edits and deletions capture the list audience before altering the grants
  and publish it in batches of at most 500 viewers.
- Declining a call on one device must stop ringing on every other device — this
  regressed once (#7092); route the decline through the shared call state, not
  a per-device signal.
- The team-memory helper only compiles with the `ports` feature (#7912) — don't
  reintroduce an unconditional dependency on it.
- Treat DATE property literals as non-matches; apply ordinary boolean negation and keep non-date call filtering unchanged.
- RTC tokens live 6h and can't be revoked, and LiveKit recreates a deleted room
  when one connects. Only a room an archived session ran in, with no live
  session in it, is orphaned (`get_ended_session_call`): room names are never
  reused, and a call id goes live again only for a resumed scheduled meeting,
  in a new room. Meeting preparations and get-or-create candidate rooms have
  no `calls` row yet and must be left alone.
- Bot RTC identities use `bot|<uuid>`. Webhooks never write bot attendance or
  participant events; an archived call's recreated room evicts the bot.
- `enable-programmatic-calls` fails closed for explicit start and leave. For
  `POST /call/record/{call_id}/join`, only `MacroUserAuthentication::is_human_session()`
  bypasses the flag; API credentials remain gated. Programs are refused before
  the flag (see below), and the domain service still
  checks live-call admission and returns Gone for ended calls. Meeting join
  ignores optional join settings while disabled.
- Accept bodyless meeting joins even with `Content-Type: application/json`;
  shipped app clients send that header, while nonempty SDK bodies retain JSON validation and body limits.
- `GET /call/{channel_id}` remains the shipped get-or-create path. New callers
  start with `POST /call/{channel_id}` and join a specific live session with
  `POST /call/record/{call_id}/join`; the latter never creates a call.
- A call with no channel is a standalone Macro call (never team-shared, listed
  only through a viewer's own grant) unless it is imported
  (`CallRecord::imported`): its owner may share an import with the team, and
  team and channel grants list it like a channel call's (`team_shareable`,
  `list_reach`).
  Imports are not in `call_records`, so call search does not see them:
  `get_accessible_call_ids` and the search backfill read only `call_records`,
  and keep their own channel-or-own-grant rule for native calls. Making
  imports searchable means changing both, not only `list_reach`.
- A view grant alone does not admit a user to a live call. Channel membership,
  standalone ownership, attendance, or an explicit invite is required.
- Every authenticated token-producing HTTP route refuses a program
  (`macro_authorization::is_program_run`: a credential signed for an agent or a
  routine run, or `x-macro-code-execution`), because tokens reach the model,
  outlive the run and cannot be revoked. A program can drop the header with a
  raw `fetch`, so the signed claims carry the refusal. The guest join has no
  credential and checks the header only.
- A call copies its owner's recording settings (`call_recording_settings`) onto
  its `calls` row when it starts: the creator of a channel call, the organizer
  of a meeting. Read a live call's choices from that row, never the owner's
  current settings, and gate any new media started for a call (recorder,
  transcription agent, bots that capture audio) on `recording_enabled`.
- Stopping a recording stores `calls.recording_stopped_at` (set only while it
  is stopped) before it stops anything: `attach_meeting_recording` refuses a
  recorder after it, and transcript ingest drops segments outside a recorded
  stretch, so a late recorder or an agent that outlives the stop never reaches
  the record. Gate any new capture on `CallRecordingState::is_recording`, not
  `recording_enabled` alone.
- A recording's stretches live in `call_recording_parts`, keyed by call id (so
  archiving moves nothing; deleting the record deletes them). A call never
  stopped has no rows and keeps its one recording on its own row; the first
  stop writes part 0 from that row, and each resume adds a part with its own
  recorder (`attach_recording_part`); so does each later session of a resumed
  scheduled meeting. The record's own `egress_id`, `recording_key` and
  `recording_started_at` stay part 0's, so older readers (previews, the call
  list, downloads without `part`) keep working; recorder webhooks update both
  by egress id. Archive closes an open part at the session's end.
- Discarding a recording stores the stop and, in the same transaction, stamps
  `calls.recording_discarded_at` and `recording_discarded_by` (copied onto
  `call_records` at archive), marks the live session's parts
  `discarded_at`, clears the call's own (the session's first part's)
  recorder, file and preview, and deletes its `call_transcripts`; it runs as
  a `RecordingChange` like a stop, announcing the discard (never a plain stop)
  beside the media stop, then deleting the parts' files. A discard reaches
  only the live session: parts that started at or after its
  `calls.created_at`. An earlier session of a resumed meeting is an ended
  record (part 0 is its recording, copied from `call_records`), so its parts,
  record columns, transcript and summary stay. Discarded parts keep their
  rows and file keys: a recorder that finishes later finds its part
  discarded and its file is deleted, never attached, and a resume numbers its
  part after them. A start-up recorder whose attach a discard refused goes on
  the session's first part (`attach_meeting_recording`), so its file is
  deleted the same way. A part's files stay pending (`files_deleted_at`
  unset) until their delete succeeds; storing a key on a discarded part (a
  late recorder, the preview handler) makes it pending again, and the stale
  call sweeper deletes pending files (`sweep_discarded_recording_files`);
  `delete_call` keeps pending parts for it. Readers of the record skip
  discarded parts (`read_recording_parts`). Transcript ingest takes the call's
  row `FOR KEY SHARE` and refuses a segment that began before the discard, so
  a segment in flight never outlives it; a new writer of live transcript or
  recording rows must respect `recording_discarded_at` the same way. The
  discard also deletes the `voice` rows ingest made from the session's speech
  (`source_call_id`, `source_spoken_at`, set only when ingest inserts one);
  a refused late segment deletes the voice made for it. Voices are
  first-wins deduplicated with no centroid, so another call that matched one
  loses the reference (`ON DELETE SET NULL`) and makes its own. A new writer
  of voices from call audio must set the source. A first discard publishes
  `call.recording_discarded` with the actor on `macro.calls`.
- Stop, discard and resume each hold the call's recording
  (`recording_change_until`, a 30 s lease) for their whole run; a second one
  waits up to 10 s for the hold, then gets 409: a stop lists and
  deletes every transcription dispatch in the room, so it must never run beside
  a resume that just dispatched one, and the later room announcement must be
  the one that holds. Each runs on its own task (`RecordingChange`) and
  answers the owner once the change is stored and announced; the recorder and
  the agent (stopping takes under a second, starting a recorder seconds) go on
  after the answer, still under the hold, which is let go only when they are
  done. A stop stops its media at once beside the announcement and retries a
  failure five times over about 8 s; it never announces recording again. A
  recorder still running then is tried again for about four minutes after the
  hold is let go (`keep_stopping_runaway_recorder`, counted as
  `call.recording.runaway_recorders`), since it writes into the stopped part's
  file. The service tracks these tasks: a host awaits
  `CallServiceImpl::finish_recording_changes` after its graceful shutdown. A
  resume announces before it starts the recorder and the agent, so a
  participant who never agreed unpublishes first; when the announcement or
  the media fail it runs the stop's steps (`roll_back_resume`) and announces
  the stop with `resumeFailed`, which the owner's client reports, so nobody is
  told it records while nothing does. The call's start-up agent dispatch holds
  the recording too, and dispatches nothing once the owner has stopped it (a
  resume dispatches its own agent).
- `edit_call_record_handler` refuses share permission and team sharing
  changes from a scoped agent session
  (`agent_correlation::context::refuse_sharing`, 403); a new sharing field
  joins that check.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
