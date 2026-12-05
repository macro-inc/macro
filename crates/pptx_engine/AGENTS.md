# pptx_engine

A from-scratch PowerPoint engine (parse, render, edit, save), native and wasm
for the browser editor. Read `README.md` (architecture, editing model, known
gaps) before `src/lib.rs`.

## Checks

- `cargo test -p pptx_engine` runs the corpus regression against
  `tests/corpus/baseline.json`; see `tests/corpus/README.md` to update it.
- In `apps/web`: `just build-pptx-engine-wasm`.

## Gotchas

- `EditOp` (`src/edit/ops.rs`) is shared by the browser editor and the
  `EditPresentation` AI tool. New op types derive `schemars::JsonSchema` under
  `schema` and `utoipa::ToSchema` under `openapi`: the storage routes and SDK
  types use both.
- Wire types (outlines, ops, results) also derive `specta::Type` under
  `typescript`; after changing one, run `just gen-pptx-engine-types` in
  `apps/web`. Never edit `pptx-engine/generated/types.ts` by hand.
- A closed set of names an outline reports is an enum in
  `src/inspect/names.rs` with `Unrecognized(String)`, never a `String` or a
  parse that drops an unknown name.
