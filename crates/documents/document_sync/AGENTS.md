# document_sync

## What it is

Part of the Documents (collaborative editing/sync) feature — a hex crate
defining the sync wakeup dispatch port and an axum router shim, used by
`document_storage_service`'s in-process sync integration. Package name is
`document_sync` (not `sync_service`) — depend on it with
`document_sync = { workspace = true }`.

## Start here

- `core/src/models.rs`, `core/src/ports.rs`: bulk wakeup payloads and the
  fire-and-forget dispatch contract.
- `inbound/src/axum_router.rs` (feature `inbound`): HTTP router shim.

## Scope

- Owns: the wakeup dispatch contract used by
  `services/document_storage_service`'s in-process sync integration.
- Not here: the deployed Cloudflare Durable Object sync service itself →
  `services/sync-service`; calling it over HTTP → `crates/clients/sync_service_client`.

## Boundaries

- Depends on: `macro_authorization` (feature `inbound`).
- Used by: `services/document_storage_service`, `crates/clients/sync_service_client`.

## Checks

- Check `document_sync_core` separately with no features and `inbound`
  (schema derives only), then check `document_sync_inbound` and the facade.
- `cargo test -p document_sync_core` and `cargo test -p document_sync_inbound`
  (`SQLX_OFFLINE` unset), plus the existing facade callers.
- Keep DTO and endpoint descriptions unchanged unless regenerating the API
  specs; narrow `missing_docs` expectations preserve those descriptions here.

## Related

- Rules: `.agents/rules/rust/architecture.md`
