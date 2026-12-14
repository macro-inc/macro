# computer_screen

Domain for agent teammates' screens, which people watch and team owners and
admins drive: single-use socket tickets, one driver lease per computer, audit
rows (`computer_screen_*`), and the hold that keeps the agent waiting while a
person drives. The WebSocket, guest tunnel, RFB gate and adapters live in
`services/agent_harness_service/src/computers/screen/`. Design:
[agent screen](../../../../docs/design/agent-screen.md). Layers: [`core`](core/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `just rust-test -p computer_screen_core -p computer_screen_outbound` against a migrated database, with
  `DATABASE_URL` set inside `nix develop -c env ...` (the devshell resets it to
  the shared local Postgres).

## Gotchas

- Only a person gets a ticket: `issue_ticket` refuses programs and agent
  accounts before checking rollout and permission. Tickets are stored as
  SHA-256 only and carry the issuing request's `traceparent`.
- Every lease change `pg_notify`s `computer_screen_lease_changed` in its
  transaction; `outbound/src/lease_changes.rs` holds one `LISTEN` per process.
- Socket caps (`MAX_SOCKETS_PER_VIEWER`, `MAX_SOCKETS_PER_COMPUTER`) count and
  insert non-atomically; a driving socket is never refused for the computer's
  count.
- Take-over upserts the lease only when free, lapsed or the same user's. Lease
  guards and times read `clock_timestamp()`, never `now()` (the transaction's
  start, before any wait on the row).
- A lapsed lease is released by whoever next reads it, or by
  `ScreenService::reap`; release records the hand-back and tells the guest.
- A take-over tells the agent first (`DriverSignal::driving`); if that fails
  the drive ends `Release::Refused` with `ScreenError::AgentNotPausable`. The
  agent is never frozen.
- `Release::HandBack` with a `drive` releases only while that is still the
  lease's drive, so a stale tab never ends a newer drive.
- `claim_notices` claims with `FOR UPDATE SKIP LOCKED`; success deletes and
  failure returns each by its `NoticeClaim`, so an expired claim never returns
  a later one's. Notices name the driver by name only.
- `thaw_*`, the `computer_screen_drives_thaw_owed` index and the `unpaused` end
  reason are left from the retired freeze; a later migration drops them once no
  replica runs it.
- Expired tickets and undelivered notices (`NOTICE_KEPT_FOR`) are deleted with
  new tickets; sessions and drives are audit rows, ended `lost` when a gone
  process left them open.
