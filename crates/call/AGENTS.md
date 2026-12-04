# call

## What it is

Part of Calls: video/audio call management on LiveKit (hexagonal): call
lifecycle, rooms, scheduled-meeting sessions, recordings, transcripts and
in-call chat.

## Start here

- `src/domain/service.rs`, `src/domain/models.rs`: lifecycle, start/join/leave
  policy and admission; keep decisions out of HTTP handlers.
- `src/domain/meetings.rs`, `src/outbound/pg_call_repo/meetings.rs`: meeting
  links and session allocation (`Meeting::resumes_call`).
- `src/domain/service/recording.rs`, `src/outbound/pg_call_repo/recording.rs`:
  recording settings, stop/resume and recording parts.
- `src/outbound/pg_call_repo/lifecycle.rs`: archival (empty and program-only).
- `src/inbound/stale_call_sweeper.rs` + `src/domain/service/orphan_rooms.rs`.
- `src/outbound/pg_call_repo/call_list.rs`: the call list behind Soup and CRM.

## Scope

- Not here: channel messages → `crates/channels`; guest-chat message storage
  → `crates/messages`; meeting scheduling → `crates/calendar_events`,
  `crates/calendar_scheduling`.

## Boundaries

- Used by: `soup`, `crm`, `memory`, `ai_tools`, `agent_trigger`,
  `calendar_events` (meeting links), `document_storage_service` (routes).

## Checks

- `cargo test -p call` (`SQLX_OFFLINE` unset).
- `just -f crates/call/justfile check`: all-features compile check.

## Gotchas

- A call id lives in exactly one of `calls`, `call_records` or an imported
  `call_entities` row, except a resumed scheduled meeting, which is in both
  `calls` and `call_records`: the live `calls` row must win every read, and
  post-archive writers check `ended_at` hasn't moved.
- Late writers (recorder attach, egress webhooks, transcript ingest) find
  their session by room or egress id, never by call id alone. Room names are
  never reused, and empty rooms are always torn down.
- RTC tokens live 6 h and can't be revoked, and LiveKit recreates a deleted
  room on connect; only rooms of archived sessions with no live session are
  orphans. Leave meeting preparations and candidate rooms alone.
- Every token-producing route refuses programs
  (`macro_authorization::is_program_run`, signed claims); `GET
  /call/record/{id}` omits presigned recording URLs for programs, and
  `POST /call/record/{id}/link` refuses programs and bots.
- A view grant alone never admits a user to a live call (membership,
  ownership, attendance or invite). `enable-programmatic-calls` fails closed;
  only human sessions bypass it on join.
- A live call's recording choices are copied onto its `calls` row at start;
  read them there, never the owner's current settings. Gate any new capture
  on `CallRecordingState::is_recording`, not `recording_enabled` alone.
- Stop/resume hold `recording_change_until` (30 s lease, second caller 409)
  and run on their own task; a failed resume rolls back and announces
  `resumeFailed`. Never announce recording while nothing records.
- Record columns describe part 0; later stretches are
  `call_recording_parts`, so readers without `?part=` keep working.
- A call's discussion is fixed in `call_entities.discussion` at creation
  (`docs/design/call-chat-in-channel.md`).
- Decline must stop ringing on every device through shared call state.
- Bot identities are `bot|<uuid>`; webhooks never write bot attendance.
- Sharing edits from a scoped agent session are refused
  (`agent_correlation::context::refuse_sharing`); new sharing fields join it.
- The team-memory helper compiles only with `ports`; keep it conditional.
- `GET /call/{channel_id}` is the legacy get-or-create; new callers use
  `POST /call/{channel_id}` and `POST /call/record/{call_id}/join` (never
  creates). Accept bodyless joins sent with a JSON content type.

## Related

- Docs: `docs/design/call-chat-in-channel.md`, `docs/design/call-guest-chat.md`
- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`
