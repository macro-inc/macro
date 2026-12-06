# call

Calls on LiveKit: lifecycle, rooms, scheduled-meeting sessions, recordings,
transcripts and in-call chat. Keep start/join/leave policy in `src/domain/`,
never in HTTP handlers.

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
- Every token-producing route refuses programs (`is_program_run`, signed
  claims); `GET /call/record/{id}` omits presigned recording URLs for
  programs, and `POST /call/record/{id}/link` refuses programs and bots.
- A view grant alone never admits a user to a live call (membership,
  ownership, attendance or invite). `enable-programmatic-calls` fails closed;
  only human sessions bypass it on join.
- A live call's recording choices are copied onto its `calls` row at start;
  read them there. Gate new capture on `CallRecordingState::is_recording`,
  and never announce recording while nothing records.
- Stop/resume hold `recording_change_until` (30 s lease, second caller 409)
  on their own task; a failed resume rolls back and announces `resumeFailed`.
- Record columns describe part 0; later stretches are
  `call_recording_parts`, so readers without `?part=` keep working.
- A call's discussion is fixed in `call_entities.discussion` at creation
  (`docs/design/call-chat-in-channel.md`).
- Decline stops ringing on every device through shared call state. Bot
  identities are `bot|<uuid>`; webhooks never write bot attendance.
- `GET /call/record/{call_id}/permissions` gives the owner the full sharing policy (`call_entities`); `CallRecord` lacks channel and link grants.
- Sharing edits from a scoped agent session are refused (`refuse_sharing`); new sharing fields join it.
- A channel-less call is standalone (never team-shared) unless imported
  (`CallRecord::imported`, `team_shareable`, `list_reach`). Imports are not in
  `call_records`, so call search (`get_accessible_call_ids` and search
  backfill) omits them; making imports searchable requires updating both.
- `GET /call/{channel_id}` is the legacy get-or-create; new callers use
  `POST /call/{channel_id}` and `POST /call/record/{call_id}/join` (never
  creates). Accept bodyless joins sent with a JSON content type.
- Archive/delete appends a call-root change per `channel_change_db_utils`.

## Checks

- `cargo test -p call` (`SQLX_OFFLINE` unset); `just -f crates/call/justfile check`
  compiles every feature.
