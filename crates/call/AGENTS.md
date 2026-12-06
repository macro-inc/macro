# call

LiveKit call lifecycle, scheduled sessions, recording and chat. Keep
start/join/leave policy in `src/domain/`.

## Gotchas

- A call id lives in `calls`, `call_records` or an imported `call_entities`
  row. Resumed meetings can be in both call tables: the live row wins reads,
  and post-archive writers check `ended_at` hasn't moved.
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
- Send call-ID-only gateway invalidations to current grantees after committed
  attendance changes, including partial reconciliation. Refresh live records
  on gateway open and window focus.
- Owners read the full policy at `GET /call/record/{call_id}/permissions`
  keyed by `call_entities`. `CallRecord` omits channel and link grants. Apply
  `refuse_sharing` to all sharing edits from scoped agent sessions.
- A channel-less call is standalone (never team-shared) unless imported
  (`CallRecord::imported`, `team_shareable`, `list_reach`). Imports are not in
  `call_records`, so call search (`get_accessible_call_ids` and search
  backfill) omits them; making imports searchable requires updating both.
- `GET /call/{channel_id}` is the legacy get-or-create; new callers use
  `POST /call/{channel_id}` and `POST /call/record/{call_id}/join` (never
  creates). Accept bodyless joins sent with a JSON content type.

## Checks

- Run `cargo test -p call` (`SQLX_OFFLINE` unset) and `just -f crates/call/justfile check`.
