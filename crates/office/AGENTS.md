# crates/office

## What it is

Shared OOXML/OPC foundation (`opc_core`) and standardized corpus + CRDT-convergence conformance harness (`office_conformance`) reused across Office format engines.

## Scope

- Owns: format-agnostic ECMA-376 OPC container I/O, `[Content_Types].xml`, `.rels` graph, raw-bytes passthrough guard, `AssetStore`, `OfficeEngine`, and engine conformance verification.
- Not here: format-specific `.docx`/`.pptx`/`.xlsx` semantics → `crates/office/{word,slides,sheets}/` (and legacy `crates/engines/`).

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `opc_core` | `engines` | Pure-Rust, zero-I/O, wasm-safe OPC container, validated newtypes, `RawGuard`, `AssetStore`, and `OfficeEngine`. |
| `office_conformance` | `testing` | Dev-only conformance harness: `FakeAssetStore`, OPC invariant/diff checks, round-trip/surgical-edit/CRDT-convergence suites, and corpus/scorecard hooks. |
| [`office_assets/`](office_assets/AGENTS.md) | `core` / `outbound` | Hexagonal `AssetStore` → private document-scoped S3 (`office-assets/{document_id}/{sha256}`) bridge (`office_assets_core`, `office_assets_outbound`). |
| [`office_runtime/`](office_runtime/AGENTS.md) | `core` / `inbound` / `outbound` | Unified `.docx`/`.pptx`/`.xlsx`/`.xlsm` lazy-upgrade, export, projection, private asset routes, and CAS edit runtime (`office_runtime_core`, `office_runtime_inbound`, `office_runtime_outbound`). |
| [`sheets/`](sheets/AGENTS.md) | `core` | Hexagonal SpreadsheetML (`.xlsx`) format engine family (`sheets_core`). |
| [`slides/`](slides/AGENTS.md) | `core` | Hexagonal PresentationML (`.pptx`) format engine family (`slides_core`). |
| [`word/`](word/AGENTS.md) | `core` | Hexagonal WordprocessingML (`.docx`) + unified Lexical Markdown engine family (`word_core`). |

## Gotchas

- `opc_core` must remain zero-I/O and wasm-safe: no `tokio`, `reqwest`, `sqlx`, `aws-*`, or `std::fs` in library code, and zero slide/word/sheet constants or semantics.
- `opc_core` is excluded as `not_hexagonal` in [`crate_hex_split.py`](../../checks/checks/python/crate_hex_split.py); never add `src/ports` or `src/domain` modules.
- `office_conformance` lives in the `testing` (`dev_only = true`) layer in [`.config/layers.toml`](../../.config/layers.toml); only dev-dependencies may point to it.
- Keep `#![deny(missing_docs)]` on both library crates and place unit tests in sibling `test.rs` files ([Rust rules](../../.agents/rules/rust/code.md)).
