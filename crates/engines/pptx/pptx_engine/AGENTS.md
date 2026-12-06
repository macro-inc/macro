# pptx_engine

A from-scratch PowerPoint engine (parse, render, edit, save), native and wasm
for the browser editor. Read `README.md` (architecture, editing model, known
gaps) before `src/lib.rs`.

## Checks

- `cargo test -p pptx_native_engine` runs the corpus regression against
  `tests/corpus/baseline.json`; see `tests/corpus/README.md` to update it.
- `just pptx-loop` (repo root): LibreOffice-referenced fidelity score,
  round-trip, and a scoreboard row (`tests/corpus/README.md`).
- In `apps/web`: `just build-pptx-engine-wasm`.

## Gotchas

- `EditOp` (`src/edit/ops.rs`) is shared by the browser editor and the
  `EditPresentation` AI tool. New op types derive `schemars::JsonSchema` under
  `schema` and `utoipa::ToSchema` under `openapi`: the storage routes and SDK
  types use both.
- Font files are unpacked by `font_db` (WOFF/WOFF2), the shared font crate;
  the font database in `src/font.rs` is meant to move there, so add shared
  font code to `font_db` rather than here.
