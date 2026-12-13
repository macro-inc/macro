# crates/office/office_assets

## What it is

Hexagonal asset-storage bridge connecting pure [`opc_core::AssetStore`](../opc_core/Cargo.toml) engines to private document-scoped S3 storage (`office-assets/{document_id}/{sha256}`) without creating hidden `Document` rows or exposing media on a public CDN.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `office_assets_core` (`core/`) | `core` | Pure, zero-I/O `AssetDocumentScope`, `AsyncAssetBlobStore` port, `AssetPolicy`, `StagedAssetStore`, `collect_loro_asset_descriptors`, and `OfficeAssetOrchestrator` (`put_asset_bytes` / `get_asset_bytes` + staging/prefetch). |
| `office_assets_outbound` (`outbound/`) | `outbound` | `DocumentS3AssetBlobStore` (private S3 adapter over `document_storage_bucket`), `office_asset_prefix` / `copy_document_assets` / `delete_document_assets`, and `BlockingAssetBridge` / `run_engine_blocking`. |

## Gotchas

- `office_assets_core` must remain zero-I/O: no `reqwest`, `sqlx`, `aws-*`, or `tokio` I/O features.
- Embedded Office binaries go strictly through private document-scoped S3 (`office-assets/{document_id}/{sha256}`) behind `AssetStore` — never the public `static_file_service` bucket, never hidden `Document` rows, and never inline in Loro.
- Always enforce `AssetPolicy::max_asset_bytes` via bounded streaming reads (never blindly trust `Content-Length`), verify `Sha256Hex` and `byte_len` on every fetched blob, and never fabricate synthetic `BlobRef`s on unstaged writes.
- Listed as `"no_inbound"` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py); `office_assets_core` is excluded from `workspace-hack` in [`.config/hakari.toml`](../../../.config/hakari.toml).
- Keep `#![deny(missing_docs)]` and place tests in sibling `test.rs` files ([Rust rules](../../../.agents/rules/rust/code.md)).
