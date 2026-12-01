# granola_sync

## What it is

Imports Granola meeting notes as private Macro calls. Sync follows the user's
Granola connection, as the `connectors` services count it; there are no user
controls or user routes.

## How it works

The worker (`inbound::run_worker`) reconciles every 30 seconds: each user
whose Granola connection gives API access (`ApiConnectionsService::holders`)
gets one webhook at the widest scope the key accepts (`All`, falling back to
`Workspace`), and syncs whose connection went away are stopped. Granola posts
signed events to the public webhook route; they are stored durably, then
leased, fetched through `ApiConnectionsService::call`, and ingested through
`call_core::imports`. A user connecting Granola starts their sync over at
once (`inbound::connected_hook`, on the `/connectors` connect hook), and
reconcile keeps a holder whose connection could not be resolved: `holders`
fails rather than leave them out, so nothing is stopped on an outage.

Webhooks only bring new activity, so each enabled sync also backfills the
notes the key can already see (`SyncService::backfill`). It runs only for
users the backend flag `enable-granola-backfill` opts in (`outbound::rollout`;
off without a PostHog key or flag), otherwise the page is deferred without
calling Granola: ten minutes, doubling per deferral in a row, up to an hour,
so a user opted in later starts within the hour, or at once on reconnect. The worker leases one page of `GET /notes` (10 notes)
at a time while no delivery waits, fetches each live note through the same
adapter and mapper as a delivery, imports it at once, and saves the next
cursor after the page. Each imported note is recorded on the page
(`backfill_handled`), so a retried page skips it and makes progress. A page
has a 120 s budget, inside the worker's 300 s timeout, so it always records
its outcome. Each attempted note has a 20 s budget and a durable retry count.
Notes outside the page budget remain eligible for another claim. After five
individual failures, a note is skipped and its ID and `SkipReason` are kept in
`backfill_skipped` (the newest 1000). Repeated cursors, a traversal of 4,096
continuations, and five successive listing failures stop the backfill with a
typed reason. A structured cursor validation error can restart one traversal.
A 429 keeps the attempt and reschedules either kind of job using Granola's
`Retry-After` (a minute when absent, capped at a week). Reconnecting starts a
new backfill.

## Start here

- `core/src/service.rs`: `plan` decides start/stop; `start` handles scope fallback.
- `outbound/src/pg_repo.rs`: reservation, leases, backfill cursors, and encrypted signing secrets.

## Scope

- Owns: webhook lifecycle, delivery verification and deduplication, history backfill, Granola note mapping.
- Not here: call storage and reads → `crates/comms/call`; which Granola connection counts and how it is called → `crates/integrations/connectors`.

## Boundaries

- Depends on: `call_core` import port (the outbound adapter retains `call`), `connectors` `ApiConnectionsService` (tests use its `FakeConnectors`).
- Used by: `services/agent_harness_service` (composition root, worker, webhook route).
  Its `calls` is wrapped in `database_syncs::inbound::call_imports::SyncOnCallImport`,
  so each ingest marks the owner's synced Granola tables due.

## Checks

- `cargo test -p granola_sync_core` for reconciliation policy.
- `cargo test -p granola_sync_inbound` for webhook and connector-hook contracts.
- `cargo test -p granola_sync_outbound` for adapters and connector-backed
  reconciliation (DB tests; leave `SQLX_OFFLINE` unset).

## Gotchas

- Granola only accepts public HTTPS webhook URLs, built from the harness `MCP_CLIENT_PUBLIC_URL`;
  reconcile is a no-op otherwise. Local stacks need a tunnel on
  `/cognition/integrations/granola/webhooks`.
- Granola discards a delivery permanently on 401 or other 4xx; return 503 while
  setup is still in flight so it retries.
- `namespace` must survive reconnects: it is the import identity in
  `call_entity_sources`, so re-registering never duplicates calls.
- Never log provider response bodies; webhook registration returns the signing secret.
- Backfill and webhooks may import the same note; both use the connection's
  `namespace` and the note ID, so the call import upserts one call. Deleted
  notes are skipped and private scratch notes are never imported, on both paths.
- Granola lists only notes with a generated summary, newest first, at most 30
  per page, and allows 5 requests a second; backfill lists 10 and paces notes
  at 500 ms (two or more requests each).
- A workspace-scope key can backfill the workspace's shared notes within the
  traversal limit. Keep `enable-granola-backfill` targeted.
- When workspace admins disable API transcript access, imports still include
  the note summary. A 404 counts as missing content only if Granola supplies
  `NOT_FOUND` or `NOTE_NOT_FOUND`. Use the canonical response ID for stored
  identity even when the request used different casing.
- An imported call starts at its first transcript segment, else its calendar
  event's scheduled start, else the note's creation time.
- Sync is off for users on Macro Connect: Connect holds Granola as MCP only, so
  their connection gives no API access and they are not holders.
- The connectors services name no account, so reconcile cannot see a
  reconnect to a different Granola account; the connect hook restarting the
  sync is what moves the webhook. `account_id` on `granola_sync_connections`
  only keeps older rows' values.

## Related

- Docs: `docs/agent-guide/calls.md` (Imported Granola meetings)
