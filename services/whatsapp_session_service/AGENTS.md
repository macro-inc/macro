# whatsapp_session_service

## What it is

WhatsApp linked devices: one whatsmeow client per linked personal WhatsApp
account, run by whichever replica holds the account's Postgres advisory lock.
It pairs devices, keeps group rosters and chat lists current, ingests added
chats through `whatsapp_linked`'s `SessionService`, and dispatches the sends DSS
records. No HTTP API besides `GET /health`: DSS talks to it only through rows
and `NOTIFY` (`src/outbound/signals.rs`).

## Start here

- `src/replica.rs`: `replica::start` composes one replica; `main.rs` and the
  end-to-end tests (fake server, fake KMS, short `Timings`) both use it.
- `src/domain/supervisor.rs`: which accounts this replica takes and drains.
- `src/domain/account.rs`: one account's runner; `src/domain/account/` holds
  lookups and history backfill.
- `src/domain/inbound.rs`: durable inbound (enqueue before ack, replay later).
- `src/outbound/whatsapp.rs` + `src/outbound/whatsapp/events.rs`: the whatsmeow
  client and event mapping.
- `src/outbound/lease.rs`: the dedicated advisory-lock connection.

## Scope

- Not here: domain and storage rules → `crates/whatsapp_linked`; the device
  store → `crates/whatsapp_store_pg`; the protocol client → `crates/whatsmeow`;
  HTTP routes → document storage service.

## Checks

- `cargo test -p whatsapp_session_service` (`SQLX_OFFLINE` unset; lease tests
  need Postgres).

## Gotchas

- `DATABASE_URL` must be the RDS instance endpoint, never RDS Proxy: the proxy
  reaps idle connections, dropping advisory locks and `LISTEN`. Never open a
  transaction on the lock connection (idle-in-transaction kills it at 5 min).
- Every domain and store write is fenced by the account's `lease_epoch`;
  `Fenced` stops the account. On release, unlock before `NOTIFY`, or the next
  replica's `try_lock` loses the race.
- The event handler acks a node only after `enqueue_inbound`, and never waits on
  the runner or the socket. An event acknowledged without storing logs
  `whatsapp.inbound.skipped` with a `reason`.
- Every send sets `no_disconnect_retry`: a send cut off by a disconnect is
  `unknown`, never resent automatically; a later echo settles it.
- Box whatsmeow's media, send and history futures, or nesting them overflows a
  2 MiB stack in debug builds (the local stack runs debug binaries).
- Never ask the phone for history or look numbers up on our own: history only
  continues imports the owner started, and lookups answer explicit owner
  requests (WhatsApp bans bulk usync).
- A KMS outage wipes nothing (accounts exit `Failed` and retry); a KMS refusal
  makes devices unreadable and connected accounts `logged_out`. Check the key
  and task role before asking people to re-pair.
- Seal media locators with `PgWhatsAppStore::seal` before they leave the process.
- Telemetry uses opaque ids only, never JIDs, phone numbers, QR codes or text.
  `infra/stacks/monitoring/monitors/whatsapp-session.ts` reads the
  `telemetry_event` log fields; keep their names.
- Builds from the shared `docker/Dockerfile`.

## Operations

- Stop all traffic: scale the ECS service to 0; accounts stay `connected` and
  sends recorded meanwhile expire unsent. The web flag only hides the UI.
- Stuck lease (`accounts_unowned` > 0): find the holder in `pg_locks` by
  `hashtextextended('whatsapp-account:<id>', 0)`; if its replica is gone,
  `pg_terminate_backend(pid)` and the next 30 s rescan takes the account.
- Signal by hand: `SELECT pg_notify('whatsapp_pairing_requested',
  '{"id":"<pairing id>"}')`.

## Related

- Docs: `docs/architecture/whatsapp-linked-devices.md`
- `crates/whatsapp_linked/AGENTS.md` · `crates/whatsapp_store_pg/AGENTS.md` ·
  `crates/whatsmeow/AGENTS.md` · `infra/stacks/whatsapp-session-service/`
