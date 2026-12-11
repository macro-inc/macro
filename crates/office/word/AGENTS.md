# crates/office/word

## What it is

Hexagonal Layer 3 WordprocessingML (`.docx`) and Markdown format engine unified on Lexical's document model, built on [`opc_core`](../opc_core/Cargo.toml) and `LoroDoc`.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `word_core` (`core/`) | `core` | Pure-Rust, zero-I/O, wasm-safe `.docx` + Markdown ↔ `LoroDoc` import/export, unified Lexical model, `RawGuard` passthrough, `AssetStore` binary offloading, `WordEditOp`, and `WordProjection`. |

## Gotchas

- `word_core` must remain zero-I/O and wasm32-safe: never add `tokio`, `reqwest`, `sqlx`, `aws-*`, `std::fs`, or `docx_native_engine` dependencies.
- Never inline binary media or base64 (`b64:` / `LoroValue::Binary`) into `LoroDoc`; all binary parts go through `opc_core::AssetStore` with SHA-256 verification.
- Until `inbound/` and `outbound/` adapters land, `crates/office/word` is listed as `("no_inbound", "no_outbound")` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py) and `word_core` is excluded from `workspace-hack` in [`.config/hakari.toml`](../../../.config/hakari.toml).
- Keep `#![deny(missing_docs)]` and place unit tests in sibling `test.rs` files ([Rust rules](../../../.agents/rules/rust/code.md)).
