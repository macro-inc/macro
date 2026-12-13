---
name: crdt-pattern
description: Layer 1 generic CRDT transport, session lifecycle, optimistic concurrency, snapshot modes, and backwards-compatible content location for Loro-backed documents and surfaces. Use when modifying sync_service, document_sync, collab_surface, sync_service_client, or @macro-inc/collaboration, or wiring any document type or server peer to Loro.
---

# CRDT transport and session pattern (Layer 1)

Layer 1 provides generic, format-agnostic real-time synchronization over Loro
CRDT rooms. Every collaborative document type and embedded collab surface builds
on this layer without adding format-specific awareness to it.

## Scope

Layer 1 spans these crates and packages:

- [`services/sync_service`](../../../services/sync_service/AGENTS.md): Cloudflare
  Worker (Rust/wasm) hosting one Durable Object ("room") per collaborative
  session, syncing Loro updates over WebSocket and HTTP.
- [`crates/documents/document_sync`](../../../crates/documents/document_sync/AGENTS.md):
  in-process document sync domain ports (`SyncWakeupService`) and axum router
  shim (`document_sync_core`, `document_sync_inbound`).
- [`crates/documents/collab_surface`](../../../crates/documents/collab_surface/AGENTS.md):
  UUIDv7-identified Loro sessions scoped to non-`Document` parent entities (see
  [`collab-surface-core`](../collab-surface-core/SKILL.md)).
- [`crates/clients/services/sync_service_client`](../../../crates/clients/services/sync_service_client/AGENTS.md):
  typed Rust HTTP client for `sync_service` (`document_state`, `update_document`,
  `current_state`, `version`, `initialize_from_snapshot`, `copy_document`,
  `delete`, `wakeup_fire_and_forget` / `bulk_wakeup_fire_and_forget`).
- [`packages/collaboration`](../../../packages/collaboration/README.md)
  (`@macro-inc/collaboration`): browser and worker Loro manager, sync engine,
  awareness, snapshots, write-ahead log (WAL), and WebSocket runtime.

## Hard boundary invariant

**Zero format-specific logic ever enters Layer 1.** Spreadsheet cells, slide
shapes, Word paragraphs, OOXML/OPC packaging, canvas nodes, and Lexical editor
models do not belong in `sync_service`, `document_sync`, `collab_surface`,
`sync_service_client`, or the generic `@macro-inc/collaboration` transport.

- Layer 1 treats every room as an opaque Loro CRDT byte stream with version
  vectors, frontiers, updates, and snapshots.
- Format codecs, OPC unpacking/repacking, and domain operations live strictly in
  Layers 2 and 3 ([`office-pattern`](../office-pattern/SKILL.md)) or in
  feature-owned editor packages.
- Keep per-update work inside a Durable Object room proportional to the update:
  a room processes one request or frame at a time behind `mutation_barrier`, and
  history-proportional work (`LoroDoc::diff`, `fork`, checkouts) stalls connects.
- Every path that writes operations registers its peer IDs in D1
  `peer_user_map` so history and blame resolve authors. Never reuse an AI peer
  ID.
- Atomic state reads and writes require a scoped `DocumentPermissionToken` JWT
  bound to the target `document_id`; the internal service key alone grants no
  access on `/state` or `/update`.

## Concurrency, snapshots, and binary hygiene

### Optimistic concurrency (`expectedRevision`)

Server peers edit a live room through compare-and-swap via
[`SyncServiceClient`](../../../crates/clients/services/sync_service_client/src/document_state.rs):

1. Read editable state with `document_state(document_id, &token)`
   (`GET /document/{id}/state?shallow=true`) → `DocumentState { snapshot, revision }`.
2. Load `snapshot` into a local `LoroDoc`, apply domain operations addressing
   stable container IDs, and export only the incremental Loro **update** (never
   a full snapshot).
3. Commit with `update_document(document_id, &token, &revision, &update)`
   (`POST /document/{id}/update` with `{"expectedRevision", "update"}`).
4. On `409 Conflict` (`DocumentUpdate::Conflict`), re-read fresh state, replay
   the domain operations against the new state, and retry with a small bounded
   attempt cap (typically 3 retries before returning a retryable conflict error).
   Retrying an already-applied Loro update is idempotent.

### Stateless server reads vs editable and full snapshots

Pick the narrowest export mode that satisfies the caller:

| Use case | API / Export mode | Why |
| --- | --- | --- |
| Stateless server reads (export, search indexing, text extraction, previews) | `SyncServiceClient::current_state` → `POST /document/{id}/snapshot` (`{"mode": "state"}`, `ExportMode::StateOnly`) | Drops history, returns `x-document-version`, and avoids the 4 MiB `/state` cap (bounded by `MAX_CURRENT_STATE_BYTES`). Pair with `version()` (`GET /document/{id}/metadata`) for cache checks. |
| Server peer edits | `SyncServiceClient::document_state` → `GET /document/{id}/state?shallow=true` | Uses `compact_snapshot::export` / `document::shallow_snapshot` to keep the editable revision compact while falling back to full `ExportMode::Snapshot` when cheap. |
| Version history, blame, archive | Full `ExportMode::Snapshot` | Preserves full op history and peer frontiers for `checkout` / `revert_to`. |

In `services/sync_service`, always export compact snapshots through
`DocumentState::export_compact_snapshot` or `document::shallow_snapshot` — never
call `ExportMode::ShallowSnapshot` directly.

### Shallow snapshots and history retention

- Full history remains cheap only while Loro rooms hold structured text and
  metadata.
- Before truncating long-lived room history to a shallow snapshot frontier,
  archive the full Loro snapshot so older checkpoints remain inspectable.
- Peers with unmerged edits predating a shallow cut cannot import across the cut,
  and Loro `Cursor` resolution is not guaranteed after a shallow trim; anchored
  side systems must store structural fallbacks alongside cursors.

### Never inline large binaries or media into Loro

- Never write images, audio, video, embedded fonts, or raw binary blobs into
  Loro containers as base64 strings, data URLs, or `LoroValue::Binary`.
- Inlined binaries remain in the op log permanently, slow cold opens for every
  peer, inflate Durable Object isolate memory, and hit `MAX_BINARY_BYTES` (4 MiB
  on `/state` and `/update`).
- Store binary media in private document-scoped S3 behind `AssetStore`
  ([`crates/office/office_assets`](../../../crates/office/office_assets/AGENTS.md),
  keyed `office-assets/{document_id}/{sha256}` and served via authenticated
  document-scoped routes — never the public `static_file_service` bucket for
  confidential document media) and store only the resulting `BlobRef`
  (`doc:<sha256>`) and SHA-256 digest in Loro.

## Backwards compatibility (`DocumentContentLocation`)

[`DocumentContentLocation`](../../../crates/documents/documents/core/src/content.rs)
tracks where a document's canonical content lives (`ObjectStorage`,
`SyncService`, `DocxBomParts`, `ConvertedPdf`, `Unknown`):

- Preserve existing `document_id`, URLs, `EntityAccessReceipt<T>` ACLs
  ([`cloud-storage-hexagonal-architecture`](../cloud-storage-hexagonal-architecture/SKILL.md)),
  and mentions across migration.
- Legacy `ObjectStorage`, `ConvertedPdf`, and `DocxBomParts` documents upgrade
  lazily on open (or via idempotent background migration guarded by
  `expectedRevision`) into `DocumentContentLocation::SyncService`.
- Keep the original legacy S3 bytes as an immutable v0 archive during and after
  upgrade — never overwrite or mutate the legacy object in place.
- Once a document's location is `SyncService`, the Loro room is the single
  source of truth; do not dual-write edited document payloads back to S3.

## Side systems and server peers

- **Comments and discussions** live outside the Loro document in
  [`crates/comms/messages`](../../../crates/comms/messages/AGENTS.md)
  (`MessageServiceApi`, `ThreadAnchor`), anchored to stable CRDT container IDs
  and Loro cursors plus a structural/quoted-text fallback. Keeping discussions
  out of Loro preserves Macro user identity, @mentions, notifications, and
  Comment-only permissions without granting edit access to the room.
- **Server peers** (AI tools, SDK, MCP, file export, search indexing, link
  refresh) read and mutate content through the Loro room via
  `sync_service_client` rather than reading or mutating parallel S3 payloads.

## Pre-change checklist

Before merging any Layer 1 change, verify:

1. No format-specific types, file extensions, or OOXML/editor concepts were
   added to `sync_service`, `document_sync`, `collab_surface`,
   `sync_service_client`, or `@macro-inc/collaboration` transport modules.
2. Every server write path uses `expectedRevision` with a bounded 409 retry loop
   and sends a Loro update (never a snapshot).
3. Stateless server reads use `ExportMode::StateOnly` (`current_state`), not
   full snapshots.
4. No binary media bytes are written into Loro containers.
5. Legacy `DocumentContentLocation` records upgrade lazily to `SyncService`
   without breaking `document_id`, URLs, ACLs, mentions, or v0 S3 archives.
