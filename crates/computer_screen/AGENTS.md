# computer_screen

## What it is

Agent teammates' screens: people watch, and team owners and admins drive, an
agent's computer from the web app. This crate holds the domain: single-use
socket tickets, the one driver lease per computer, the audit rows, and the
hold that keeps the agent waiting while a person drives.

## Start here

- `src/domain/service.rs`: tickets, socket caps, take-over and hand-back,
  lapse, `hold_agent`, notices.
- `src/domain/ports.rs`: `ScreenRepo`, `DriverSignal` (telling the guest),
  `ScreenAccess` (rollout, harness permission, the computer's agent), `People`.
- `src/outbound/pg.rs`: the `computer_screen_*` tables; every lease change
  `pg_notify`s `computer_screen_lease_changed` in its transaction.
- `src/outbound/lease_changes.rs`: the `LISTEN` side, one connection per
  process.

## Scope

- Owns: `computer_screen_tickets`, `_sessions` (one per socket), `_drives`
  (one per take-over), `_driver_leases`, `_agent_notices`.
- Not here: the WebSocket, guest tunnel, RFB gate, relays and the
  `ScreenAccess`/`People` adapters →
  `services/agent_harness_service/src/computers/screen/`; harness permissions
  (`View` watches, `Manage` drives) → `crates/harnesses`.

## Checks

- `cargo test -p computer_screen` against a migrated database, with
  `DATABASE_URL` set inside `nix develop -c env ...` (the devshell resets it
  to the shared local Postgres).

## Gotchas

- Only a person gets a ticket: `issue_ticket` refuses programs and agent
  accounts before checking rollout and permission. Tickets are stored as
  SHA-256 only and carry the issuing request's `traceparent`.
- Socket caps (`MAX_SOCKETS_PER_VIEWER`, `MAX_SOCKETS_PER_COMPUTER`) count and
  insert non-atomically; a driving socket is never refused for the
  computer's count.
- Take-over upserts the lease only when free, lapsed or the same user's.
  Lease guards and times read `clock_timestamp()`, never `now()` (the
  transaction's start, before any wait on the row).
- A lapsed lease is released by whoever next reads it, or by
  `ScreenService::reap`; release records the hand-back and tells the guest.
- A take-over tells the agent first (`DriverSignal::driving`); if that fails
  the drive ends `Release::Refused` and the caller gets
  `ScreenError::AgentNotPausable`. The agent is never frozen.
- `Release::HandBack` with a `drive` releases only while that is still the
  lease's drive, so a stale tab never ends a newer drive.
- `claim_notices` claims with `FOR UPDATE SKIP LOCKED`; success deletes and
  failure returns each by its `NoticeClaim`, so an expired claim never returns
  a later one's. Notices name the driver by name only.
- `thaw_*`, the `computer_screen_drives_thaw_owed` index and the `unpaused`
  end reason are left from the retired freeze; a later migration drops them
  once no replica runs it.
- Expired tickets and undelivered notices (`NOTICE_KEPT_FOR`) are deleted
  with new tickets; sessions and drives are audit rows, ended `lost` when a
  gone process left them open.

## Related

- [Agent screen design](../../docs/design/agent-screen.md)
- `crates/hosted_runtimes/AGENTS.md`
