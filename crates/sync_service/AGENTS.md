# sync_service

Domain ports and an axum router shim for `document_storage_service`'s in-process
document sync. The deployed Cloudflare Durable Object service → `services/sync_service`;
HTTP calls to it → `crates/sync_service_client`.

## Gotchas

- The package is `sync_service_hex`, not `sync_service`: depend on it with
  `path = "../sync_service", package = "sync_service_hex"` and test it with
  `cargo test -p sync_service_hex`.
