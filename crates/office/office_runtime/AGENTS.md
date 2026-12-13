# crates/office/office_runtime

## What it is

Hexagonal runtime unifying `.docx` (`word_core`), `.pptx` (`slides_core`), and `.xlsx`/`.xlsm` (`sheets_core`) over private document-scoped `office_assets`, `DocumentContentLocation` lazy upgrade, full-parity export, live projection, authenticated asset routes, and optimistic-concurrency CRDT edits.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `office_runtime_core` (`core/`) | `core` | Pure, zero-I/O `OfficeFormat`, `has_unified_office_schema`, `OfficeRuntimeError`, `OfficeDocumentRepoPort`, strictly read-only `LegacyArchiveStorePort`, `OfficeSyncRoomPort`, `OfficeComputeExecutorPort`, `OfficeRuntimeService`, and `OfficeDocumentRuntime`. |
| `office_runtime_inbound` (`inbound/`) | `inbound` | Thin Axum router (`/documents/{id}/office/{open,projection,edits,assets}`) with `DocumentAccessExtractor`, strict XSS inline MIME allowlist, and `utoipa` OpenAPI definitions. |
| `office_runtime_outbound` (`outbound/`) | `outbound` | `SyncServiceOfficeRoom`, `DocumentsCoreOfficeRepo`, read-only `S3LegacyOfficeArchive`, and bounded `TokioBlockingComputeExecutor`. |

## Gotchas

- `office_runtime_core` must remain zero-I/O: no `reqwest`, `sqlx`, `aws-*`, `sync_service_client`, or `tokio` I/O features.
- `office_runtime_inbound` must have zero `*_outbound` normal dependencies and must never serve `image/svg+xml`, HTML, PDF, fonts, or OLE inline (force `application/octet-stream` + `attachment` + `private, no-store` + `nosniff` + `default-src 'none'; sandbox`).
- `LegacyArchiveStorePort` and `S3LegacyOfficeArchive` are strictly read-only: never overwrite or delete the immutable v0 S3 archive during or after lazy upgrade.
- Stage embedded binaries via `OfficeAssetOrchestrator` scoped by `document_id` (`AssetDocumentScope`) BEFORE initializing the Loro room or entering the edit retry loop (works uniformly for User, Team, Bot, public-link, and internal callers).
- Keep `#![deny(missing_docs)]` and sibling `test.rs` files.
