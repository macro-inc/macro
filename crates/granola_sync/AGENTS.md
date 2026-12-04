# granola_sync

## What it is

Imports Granola meeting notes as private Macro calls. Sync follows the
user's Granola connection as `connectors` counts it; there are no user
controls or routes.

## How it works

- The worker (`inbound::run_worker`) reconciles every 30 s: each holder of a
  Granola API connection gets one webhook at the widest scope the key accepts
  (`All`, else `Workspace`); syncs whose connection went away stop.
- Signed webhook events are stored durably, leased, fetched through
  `ApiConnectionsService::call` and ingested through `call::domain::imports`.
  Connecting Granola restarts the sync at once (`inbound::connected_hook`).
- Each sync also backfills notes the key already sees
  (`SyncService::backfill`), a page at a time under a time budget, with
  per-note retries, skips and typed stop reasons; gated by the backend flag
  `enable-granola-backfill` (`src/outbound/rollout.rs`).

## Start here

- `src/domain/service.rs`: `plan` decides start/stop; `start` handles scope
  fallback; backfill.
- `src/outbound/pg_repo.rs`: reservations, leases, backfill cursors,
  encrypted signing secrets.
- `src/outbound/api.rs`, `src/outbound/signature.rs`: Granola calls and
  webhook verification.

## Scope

- Not here: call storage and reads → `crates/call`; which connection counts
  and how it is called → `crates/connectors`.

## Boundaries

- Used by: `services/agent_harness_service` (composition, worker, webhook
  route).

## Checks

- `cargo test -p granola_sync` (DB tests; `SQLX_OFFLINE` unset).

## Gotchas

- Granola accepts only public HTTPS webhook URLs (from the harness's
  `MCP_CLIENT_PUBLIC_URL`); local stacks need a tunnel on
  `/cognition/integrations/granola/webhooks`.
- Granola drops a delivery forever on 401 or other 4xx; answer 503 while
  setup is in flight so it retries.
- `namespace` is the import identity in `call_entity_sources` and must
  survive reconnects; backfill and webhooks upsert the same call by namespace
  and note id.
- Never log provider response bodies: registration returns the signing
  secret.
- `holders` fails rather than omit someone, so an outage stops no sync.
- Respect Granola's limits (5 requests/s; 429 reschedules by `Retry-After`).
- A workspace-scope key backfills the workspace's shared notes; keep
  `enable-granola-backfill` targeted.
- Deleted notes are skipped and private scratch notes never imported.
- Store the canonical response id, whatever casing the request used.
- Users on Macro Connect hold Granola as MCP only, so they are not holders.
- Reconcile can't see a reconnect to a different Granola account; the
  connect hook's restart moves the webhook.

## Related

- Docs: `docs/agent-guide/calls.md` (Imported Granola meetings)
