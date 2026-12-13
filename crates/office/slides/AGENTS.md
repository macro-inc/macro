# crates/office/slides

## What it is

Hexagonal Layer 3 PresentationML (`.pptx`) format engine unified on `pptx_engine::collab` Format 3 + `opcAssets`, built on [`opc_core`](../opc_core/Cargo.toml), [`pptx_native_engine`](../../engines/pptx/pptx_engine/Cargo.toml), and `LoroDoc`.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `slides_core` (`core/`) | `core` | Pure-Rust, zero-I/O, wasm-safe `.pptx` ↔ `LoroDoc` adapter delegating import/export/CRDT state to `pptx_engine::collab` Format 3 + `opcAssets`, with `RawGuard` passthrough, `AssetStore` binary offloading, `SlideEditOp`, and `DeckProjection`. |

## Gotchas

- `slides_core` must remain zero-I/O and wasm32-safe: never add `tokio`, `reqwest`, `sqlx`, `aws-*`, or `std::fs` dependencies.
- `slides_core` delegates canonical `.pptx` schema and OOXML serialization to `pptx_native_engine` (`pptx_engine`, `features = ["loro"]`), sharing one Loro room layout (`pptxMeta` format 3, `pptxParts`, `pptxTypes`, `pptxRels`, `pptxSlides`, `pptxSlideOrder`, `pptxShapes`, `pptxShapeOrder`, `pptxText`, `opcAssets`) with the browser editor and AI Slides agent.
- Never inline binary media or base64 (`b64:` / `LoroValue::Binary`) into `LoroDoc`; all binary parts go through `opc_core::AssetStore` into `opcAssets` with SHA-256 verification.
- Until `inbound/` and `outbound/` adapters land, `crates/office/slides` is listed as `("no_inbound", "no_outbound")` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py) and `slides_core` is excluded from `workspace-hack` in [`.config/hakari.toml`](../../../.config/hakari.toml).
- Keep `#![deny(missing_docs)]` and place unit tests in sibling `test.rs` files ([Rust rules](../../../.agents/rules/rust/code.md)).
