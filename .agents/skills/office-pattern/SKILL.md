---
name: office-pattern
description: Layers 2 and 3 architecture for Office document formats (.docx, .pptx, .xlsx), shared OPC/OOXML core, hexagonal format engines, embedded media policy, conformance testing, and shared frontend Office components. Use when building or changing Office crates, OOXML import/export, embedded binary handling, conformance suites, or shared Office editor chrome.
---

# Office unification pattern (Layers 2 and 3)

Office documents (`.docx`, `.pptx`, `.xlsx`) run CRDT-first on top of Layer 1
([`crdt-pattern`](../crdt-pattern/SKILL.md)). Shared OPC/OOXML mechanics live in
Layer 2, format-specific engines live in separate hexagonal Layer 3 crate
families, and browser chrome lives in shared frontend components.

## Strict three-layer architecture

```text
Layer 3: Format engines   crates/office/{word,slides,sheets}/{core,inbound,outbound}
                          (pure core import/export/edit/project + thin adapters)
                                │
                                ▼
Layer 2: Shared OPC core  crates/office/opc_core
                          (pure Rust, zero I/O, wasm-safe OPC + RawGuard + ports)
                                │
                                ▼
Layer 1: CRDT transport   services/sync_service, crates/documents/{document_sync,collab_surface},
                          crates/clients/services/sync_service_client, @macro-inc/collaboration
                          (opaque Loro sessions — zero format-specific logic)
```

Paths under `crates/office/` are the target architecture replacing and
consolidating legacy format code in `crates/engines/docx`, `crates/engines/pptx`,
and `packages/spreadsheet`. Do not add new cross-format helpers to the legacy
engine crates when they belong in `opc_core` or `conformance`.

### Layer 1: Generic CRDT transport and session

Follow [`crdt-pattern`](../crdt-pattern/SKILL.md). Never leak `.docx`, `.pptx`,
`.xlsx`, OPC, or Lexical knowledge into Layer 1.

### Layer 2: Shared OPC/OOXML foundation (`crates/office/opc_core`, target)

Pure Rust, zero I/O, synchronous, and wasm-safe (no `tokio`, `reqwest`, `sqlx`,
filesystem, or environment access). Put **only** what `.docx`, `.pptx`, and
`.xlsx` genuinely share here:

- **OPC ZIP + XML unpack/repack**: reading and writing OPC archives,
  `[Content_Types].xml`, and `.rels` relationship graphs.
- **Validated newtypes**: `PartPath`, `RelId`, `ContentType`, `BlobRef`,
  `Sha256Hex`, and `XmlFragment`. Reject malformed paths, traversal segments,
  invalid relationship IDs, and malformed digests at construction.
- **`RawGuard` passthrough guard**: stores the original XML leaf bytes alongside
  the canonical hash of the parsed model derived from them. On export, if the
  current CRDT state hashes to the stored canonical hash, emit the original raw
  bytes verbatim; only edited leaves re-serialize. Untouched parts and XML
  fragments remain byte-identical.
- **`AssetStore` port**: pure port trait for storing and resolving binary media
  parts by `BlobRef` and verifying `Sha256Hex`. Keeps all network/storage I/O
  out of Layer 2 and Layer 3 `core/`.
- **`OfficeEngine` trait**: shared contract across format engines exposing
  `import`, `export`, `apply_edit`, and `project` (text/outline/search/preview
  projections).

Keep format-specific schemas, slide/paragraph/cell models, and rendering logic
out of `opc_core`.

### Layer 3: Hexagonal format engines (`crates/office/{word,slides,sheets}`, target)

Each format is its own hexagonal crate family following
[`cloud-storage-hexagonal-architecture`](../cloud-storage-hexagonal-architecture/SKILL.md)
and [`.agents/rules/rust/architecture.md`](../../rules/rust/architecture.md):

- **`core/`** (`word_core`, `slides_core`, `sheets_core`): pure, zero-I/O,
  synchronous domain code implementing `OfficeEngine` — both Office→Loro
  `import` and Loro→real-Office `export` (`.docx`, `.pptx`, `.xlsx`), atomic
  `apply_edit`, and `project`. Depends only on `opc_core`, pure types, and
  domain ports (`AssetStore`).
- **`inbound/`** (`word_inbound`, `slides_inbound`, `sheets_inbound`): thin
  transport adapters for HTTP handlers, AI tools, MCP tools, and background
  workers. Extract auth / mint `EntityAccessReceipt<T>`, parse DTOs, call
  domain services, and map errors. No SQLx, S3, or authorization branching.
- **`outbound/`** (`word_outbound`, `slides_outbound`, `sheets_outbound`, `office_assets_outbound`, `office_runtime_outbound`):
  concrete I/O adapters implementing `AssetStore` over private document-scoped S3
  storage (`office-assets/{document_id}/{sha256}` in `document_storage_bucket`,
  [`crates/office/office_assets`](../../../crates/office/office_assets/AGENTS.md))
  and room reads/writes over `sync_service`
  ([`crates/clients/services/sync_service_client`](../../../crates/clients/services/sync_service_client/AGENTS.md)).

### Word and Markdown unification

Word (`.docx`) and Markdown (`.md`) unify on Lexical's document model for body
editing rather than maintaining two parallel rich-text models. Word-specific
OOXML metadata, styles, headers/footers, and unmodeled XML leaves stay preserved
via `opc_core` and `RawGuard` so `.docx` round-trips retain full fidelity while
sharing rich-text editing behavior with Markdown.

## Embedded media and binary parts policy

- **Store in private document-scoped S3 behind `AssetStore`**: pasted, uploaded,
  or imported images, audio, video, and embedded fonts are stored under
  `office-assets/{document_id}/{sha256}` in the private `document_storage_bucket`
  via [`office_assets`](../../../crates/office/office_assets/AGENTS.md) and served
  to browsers exclusively through authenticated document-scoped routes
  (`GET /documents/{document_id}/office/assets/{blob_id}` with `EntityAccessReceipt<ViewAccessLevel>`,
  strict inline raster/audio/video allowlist, `application/octet-stream` + `attachment`
  for SVG/HTML/other types, `Cache-Control: private, no-store`, `nosniff`, and
  `CSP: default-src 'none'; sandbox`). Never store confidential Office media in
  the public `static_file_service` bucket. The Loro document stores only
  deterministic `BlobRef` (`doc:<sha256>`) + `Sha256Hex`.
- **Never create hidden `Document` rows** for embedded media or binary parts.
- **Never inline binaries into Loro** (no base64 strings, data URLs, or
  `LoroValue::Binary` payloads in CRDT containers).
- **Drive picks stay `Document` references**: only files a user explicitly picks
  from Drive remain `Document` entity references with Drive identity and
  `EntityAccessReceipt` sharing.
- **Verify on read/export**: `AssetStore` implementations enforce bounded
  streaming reads and verify `Sha256Hex` on fetched bytes before writing binary
  parts into an exported Office archive or HTTP response.

## Backwards compatibility

- Use [`DocumentContentLocation`](../../../crates/documents/documents/core/src/content.rs)
  to lazily upgrade legacy `ObjectStorage`, `ConvertedPdf`, and `DocxBomParts`
  Office files into `DocumentContentLocation::SyncService` on open (or via
  idempotent migration guarded by `expectedRevision`).
- Preserve the original S3 bytes as an immutable v0 archive — never overwrite or
  delete them during upgrade.
- Keep existing `document_id`, URLs, `EntityAccessReceipt` ACLs, and mentions
  working without change.
- Once upgraded, downloads, PDF conversions, email attachments, search indexing,
  and document copies compute outputs from the Loro room and `AssetStore` rather
  than legacy S3 payloads or BOM part sets.

## Standardized conformance and corpus testing (`crates/office/conformance`, target)

Every format engine (`word`, `slides`, `sheets`) **must** wire into the shared
conformance harness in `crates/office/conformance` using `FakeAssetStore` (pure
in-memory, zero network or S3 I/O). Required suites per engine:

1. **Byte-identical no-op round-trip**: `import` → `export` with zero edits
   produces byte-identical OPC parts and matches all `Sha256Hex` digests.
2. **Surgical-edit preservation**: `import` → `apply_edit` → `export` modifies
   only the targeted leaf/part; every untouched part and `RawGuard`-protected
   XML leaf exports byte-identical to input.
3. **OPC invariants**: exported archives pass `[Content_Types].xml` completeness,
   valid `.rels` graph integrity (no dangling targets or duplicate `RelId`s),
   normalized `PartPath`s, and well-formed XML checks.
4. **Property-based CRDT convergence and fuzzing (`proptest`)**: randomized
   concurrent edits across multiple simulated peers converge to identical Loro
   state and export valid Office archives without panics.
5. **Visual-diff and corpus scorecard hooks**: deterministic projection/render
   hooks over corpus fixtures to catch fidelity regressions per format.

## Shared frontend Office components

Keep shared Office editor chrome in `apps/web/src/lib/core/component/` (building
on `@ui` primitives in `apps/web/src/components/ui`, alongside existing
[`TopBar`](../../../apps/web/src/lib/core/component/TopBar/Bar.tsx) and
[`DocumentBlockContainer.tsx`](../../../apps/web/src/lib/core/component/DocumentBlockContainer.tsx))
rather than duplicating UI across `block-md`, `block-write`, `block-pptx`,
`block-spreadsheet`, and `block-canvas`:

- Share editor chrome, headers/topbars, ribbons/toolbars (`OfficeRibbon`,
  target shared component), side panels, and zoom/status/export controls across
  all Office block features.
- **No redundant tooltips**: never add tooltips that repeat visible labels or
  captions (FE-24, enforced by `checks/checks/python/tooltip_similarity.py`).
  Reserve shared tooltips for icon-only, truncated, or collapsed controls (never
  native `title`), and disable them on touch.
- **Desktop and phone support**: follow
  [`.agents/rules/web/mobile.md`](../../rules/web/mobile.md) (FE-70) — switch
  desktop (`views/<name>.tsx`) and mobile (`views/mobile/<name>.tsx`) once via
  `isTouchDevice()` over shared state, using `MobileHeader`, `MobileDrawer`,
  44px touch rows, and `not-touch:` hover gating.
- **Dark and light tokens only**: follow
  [`.agents/rules/web/ui.md`](../../rules/web/ui.md) (FE-25) and
  [`.agents/rules/web/design-system.md`](../../rules/web/design-system.md)
  — use semantic theme tokens only (no raw Tailwind palettes or
  component-local color mixes) and verify both dark and light modes.

## Pre-change checklist

Before merging any Office engine or Office UI change, verify:

1. Layer boundaries hold: no format logic in Layer 1, no I/O or format-specific
   models in `opc_core`, no I/O in `crates/office/<format>/core/`.
2. Embedded media/binaries go through `AssetStore` → private document-scoped S3
   (`office-assets/{document_id}/{sha256}`) with bounded reads and `Sha256Hex`
   verification — never public `static_file_service`, never hidden `Document`
   rows, and never inline in Loro. Only explicit Drive picks remain `Document`
   references.
3. The format engine passes all `crates/office/conformance` gates with
   `FakeAssetStore` (no-op byte identity, surgical edit, OPC invariants,
   `proptest` convergence, scorecard hooks).
4. Shared chrome/ribbon/panel/zoom/export UI lives in
   `apps/web/src/lib/core/component/` with no redundant tooltips, desktop +
   phone views, and semantic dark/light tokens only.
