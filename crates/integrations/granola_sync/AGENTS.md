# granola_sync

Imports Granola meeting notes as private Macro calls, following the user's
Granola connection as `connectors` counts it; no user controls or routes. The
worker reconciles every 30 s: each API-connection holder gets one webhook at the
widest scope the key accepts (`All`, else `Workspace`). Signed events are stored,
leased, fetched and ingested through `call_core::imports`. Backfill of notes
the key already sees is gated by `enable-granola-backfill`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md), [`outbound`](outbound/AGENTS.md).

## Checks

- `cargo test -p granola_sync_core -p granola_sync_inbound -p granola_sync_outbound` (DB tests; `SQLX_OFFLINE` unset).
- Sync logic is tested over `FakeConnectors`; `outbound/tests/connector_service.rs`
  runs it end to end over `fake::over_connector_service` and the connector
  service's real core (`connector_testkit`, Granola's shipped definition, the
  vendor's fixed routes). It is its own binary: the testkit installs the
  global tracing subscriber.

## Gotchas

- Granola accepts only public HTTPS webhook URLs (the harness's
  `MCP_CLIENT_PUBLIC_URL`); local stacks need a tunnel on
  `/cognition/integrations/granola/webhooks`.
- Granola drops a delivery forever on 401 or other 4xx; answer 503 while setup
  is in flight so it retries.
- `namespace` is the import identity in `call_entity_sources` and must survive
  reconnects; backfill and webhooks upsert by namespace and note id.
- Never log provider response bodies: registration returns the signing secret.
- `holders` fails rather than omit someone, so an outage stops no sync.
- Respect Granola's limits (5 requests/s; 429 reschedules by `Retry-After`).
- A workspace-scope key backfills the workspace's shared notes: keep
  `enable-granola-backfill` targeted.
- Deleted notes are skipped; private scratch notes are never imported. Store
  the canonical response id, whatever casing the request used.
- Holders are users whose counted Granola connection includes the connector
  service's `granola` provider (a Granola API key, called through the proxy at
  `public-api.granola.ai`); `granola-mcp` alone gives no API, so its user is
  not a holder. The connection id names the credential, so a reconnect
  mid-read is `CredentialChanged`. A second Granola account connected beside
  the first is another connection; the one that counts is the lowest id
  (`rank` in connectors' `connector_service.rs`), not the newest.
- Reconcile can't see a reconnect to another Granola account; the connect
  hook's restart moves the webhook.
