# crates/office/office_assets

## What it is

Hexagonal asset-storage bridge connecting pure [`opc_core::AssetStore`](../opc_core/Cargo.toml) engines to `static_file_service` without creating hidden `Document` rows.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `office_assets_core` (`core/`) | `core` | Pure, zero-I/O `AsyncAssetBlobStore` port, `AssetPolicy`, `StagedAssetStore`, `collect_loro_asset_descriptors`, and `OfficeAssetOrchestrator`. |
| `office_assets_outbound` (`outbound/`) | `outbound` | `StaticFileAssetBlobStore` (`static_file_service_client` adapter) and `BlockingAssetBridge` / `run_engine_blocking` for `spawn_blocking` callers. |

## Gotchas

- `office_assets_core` must remain zero-I/O: no `reqwest`, `sqlx`, `aws-*`, `static_file_service_client`, or `tokio` I/O features.
- Embedded Office binaries go strictly through `static_file_service`; never create hidden `Document` rows or inline binary data in Loro.
- Always verify `Sha256Hex` and `byte_len` on fetched blobs before returning bytes to an engine, and never fabricate synthetic `BlobRef`s on unstaged writes.
- Listed as `"no_inbound"` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py); `office_assets_core` is excluded from `workspace-hack` in [`.config/hakari.toml`](../../../.config/hakari.toml).
- Keep `#![deny(missing_docs)]` and place tests in sibling `test.rs` files ([Rust rules](../../../.agents/rules/rust/code.md)).
