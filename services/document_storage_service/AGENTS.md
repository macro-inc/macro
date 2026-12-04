# document_storage_service

## What it is

Documents feature: the deployable service (DSS) hosting document and item
CRUD, the Soup GraphQL API, and most cross-entity surfaces (history,
annotations, threads, pins, recents, notifications, folders, saved views,
activity), plus mounts for search, calls, CRM, time tracking and Passwords.

## Start here

- `src/server.rs`: composition root (adapters, workers, consumers, feeds).
- `src/api.rs`: route modules; `src/api/swagger.rs` lists OpenAPI paths.
- `src/api/graphql_soup.rs`: `/items/soup/graphql` (+ `/ws`), the web's main
  read path; resolvers live in `crates/graphql_soup`.
- `src/api/graphql_soup/stream.rs`: streamed cache sync
  (`POST /soup/graphql/stream`); lanes and wire format in
  `crates/soup_sync_stream`.
- `src/api/sync.rs`: binary `/sync/ws` (outside OpenAPI); routing in
  `crates/sync_router`, document state in `services/sync_service`.
- `src/db_pools.rs`: per-task pool limits (primary, readonly, sync stream).
- `README.md`: local setup.

## Scope

- Not here: document content and collaboration → `crates/collab_surface`,
  `services/sync_service`; AI chat → `document_cognition_service`. Domain
  policy lives in each mounted crate (`passwords`, `time_tracking`, `call`,
  `access_requests`, `external_chat`, ...); DSS only composes.

## Recipes

- REST route: `src/api/<area>.rs` → `src/api.rs` → `src/api/swagger.rs`
  (register query-only schemas too) → `bun run gen-api cloud-storage` in
  `apps/web` to regenerate
  `apps/web/src/lib/service-clients/service-storage/openapi.json`.
- Soup GraphQL field: `crates/graphql_soup`, then `src/api/graphql_soup.rs`
  only if wiring changes.

## Checks

- `cargo test -p document_storage_service` (`SQLX_OFFLINE` unset; MacroDB and
  Redis via `just run_dbs`; DynamoDB via `just ensure::ensure_dynamodb` from
  this directory).
- After query changes: `nix develop --command just prepare_db` (repo root).

## Gotchas

- Ordinary Soup reads hit a replica with multi-second lag: read-after-write,
  the calendar feed (`refresh_calendar` fires on commit) and CRM-scoped reads
  (consent, exclusions, member revocation) use the primary. A read is never
  retried on the primary.
- Programs and agents: GraphQL refuses programs and every agent-session scope;
  REST `/items` and `/search` hide Macro sign-in emails from programs
  (`hide_sign_in_emails_from_programs`); sharing changes from a scoped agent
  session are refused (`agent_correlation::context::refuse_sharing`), and a
  new sharing field must join that check.
- PostHog gates fail closed (`enable-time-tracking`,
  `enable-passwords-v1`, `enable-programmatic-calls`,
  `enable-crm-thread-exclusions` on writes); a local stack turns time tracking
  and Passwords on without PostHog. The stream kill switch
  `disable-soup-sync-stream` fails open.
- Passwords: `OPENBAO_ADDRESS`, `PASSWORDS_JWT_ISSUER`, and
  `PASSWORDS_JWT_SIGNING_KEY` go together (partial config fails startup); values
  stay in OpenBao, account/membership deletion never erases items, and
  `src/outbound/passwords_vault_changes.rs` publishes committed metadata ids
  (≤ 500) to `macro.password_vault` fire-and-forget. `password_realtime` runs on
  `consumer_tracker` to feed `passwordVaultUpdates`
  (`ApiContext::graphql_password_vault_hints`); `passwords_viewer` in
  `src/api/graphql_soup.rs` injects a vault actor only for human sessions
  (`CredentialOrigin::Session`).
- The `x-macro-crm-access` hint (`src/api/middleware/crm_access.rs`) is a
  cache hint only; it never authorizes a record.
- Debug builds run 8 MiB worker stacks (`src/main.rs`); raise that rather than
  boxing futures for stack room.
- `connection_gateway`, `delete_document_worker` and `location_check` are
  default features; disabling one locally hides deployed-only bugs.
- Dev's primary shares an 8 GiB instance with every dev service: keep its pool
  limits in `src/db_pools.rs`.
- Folder duplicate/trash/restore/delete run on their own task so a dropped
  request cannot stop them partway; realtime nudges follow commits on
  `event_broker_tracker` so shutdown drains them.
- DOCX exports key on part paths and hashes; never reuse document-id-only
  archives.
- Both `/search` mounts share one `search_lanes` per process.

## Related

- Rules: `.agents/rules/rust/db.md`, `.agents/rules/observability.md`
- Docs: `docs/guides/task-templates.md`, `docs/architecture/streamed-cache-sync.md`
