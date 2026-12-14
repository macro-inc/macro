# document_sync

Domain ports and an axum router shim for `document_storage_service`'s in-process
document sync. The deployed Cloudflare Durable Object service → `services/sync_service`;
HTTP calls to it → `crates/clients/services/sync_service_client`. Layers: [`core`](core/AGENTS.md), [`inbound`](inbound/AGENTS.md).

## Gotchas

- The package is `sync_service_hex`, not `sync_service`: depend on it with
  `path = "../sync_service", package = "sync_service_hex"` and test it with
  `just rust-test -p document_sync_core -p document_sync_inbound`.
