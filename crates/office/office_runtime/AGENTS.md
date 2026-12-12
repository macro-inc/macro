# crates/office/office_runtime

## What it is

Hexagonal runtime unifying `.docx` (`word_core`), `.pptx` (`slides_core`), and `.xlsx` (`sheets_core`) over `office_assets`, `DocumentContentLocation` lazy upgrade, full-parity export, live projection, and optimistic-concurrency CRDT edits.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `office_runtime_core` (`core/`) | `core` | Pure, zero-I/O `OfficeFormat`, `OfficeRuntimeError`, `OfficeDocumentRepoPort`, strictly read-only `LegacyArchiveStorePort`, `OfficeSyncRoomPort`, and `OfficeDocumentRuntime`. |
| `office_runtime_outbound` (`outbound/`) | `outbound` | `SyncServiceOfficeRoom` (`sync_service_client`), `DocumentsCoreOfficeRepo` (`documents_core::ports::DocumentRepo`), and read-only `S3LegacyOfficeArchive`. |

## Gotchas

- `office_runtime_core` must remain zero-I/O: no `reqwest`, `sqlx`, `aws-*`, `sync_service_client`, `static_file_service_client`, or `tokio` I/O features.
- `LegacyArchiveStorePort` and `S3LegacyOfficeArchive` are strictly read-only: never overwrite or delete the immutable v0 S3 archive during or after lazy upgrade.
- Stage embedded binaries via `OfficeAssetOrchestrator` owned by the authenticated `actor: &MacroUserIdStr<'_>` BEFORE initializing the Loro room or entering the edit retry loop (handles both user- and team-owned documents).
- Listed as `"no_inbound"` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py); keep `#![deny(missing_docs)]` and sibling `test.rs` files.
