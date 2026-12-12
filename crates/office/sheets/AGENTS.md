# crates/office/sheets

## What it is

Hexagonal Layer 3 SpreadsheetML (`.xlsx`) format engine built on [`opc_core`](../opc_core/Cargo.toml) and `LoroDoc`.

## Crates

| Crate | Layer | What it is |
| --- | --- | --- |
| `sheets_core` (`core/`) | `core` | Pure-Rust, zero-I/O, wasm-safe `.xlsx` ↔ `LoroDoc` import/export, `RawGuard` passthrough, `AssetStore` binary offloading, `SheetEditOp`, and `WorkbookProjection`. |

## Gotchas

- `sheets_core` must remain zero-I/O and wasm32-safe: never add `tokio`, `reqwest`, `sqlx`, `aws-*`, or `std::fs` dependencies.
- Never inline binary media, `vbaProject.bin`, printer settings, or base64 (`b64:` / `LoroValue::Binary`) into `LoroDoc`; all binary parts go through `opc_core::AssetStore` with SHA-256 verification.
- Until `inbound/` and `outbound/` adapters land, `crates/office/sheets` is listed as `("no_inbound", "no_outbound")` in [`crate_hex_split.py`](../../../checks/checks/python/crate_hex_split.py) and `sheets_core` is excluded from `workspace-hack` in [`.config/hakari.toml`](../../../.config/hakari.toml).
- Keep `#![deny(missing_docs)]` and place unit tests in sibling `test.rs` files ([Rust rules](../../../.agents/rules/rust/code.md)).
