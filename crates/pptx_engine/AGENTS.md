# pptx_engine

## What it is

Part of the Documents feature (presentations). A from-scratch PowerPoint
(`.pptx`) engine — parse, render, edit, and save — compiled both natively
and to WebAssembly for the browser presentation editor.

## Start here

- `README.md`: architecture, the editing model, testing, and known gaps —
  read before `src/lib.rs`.
- `src/edit/ops.rs`: the `EditOp` vocabulary shared by the browser editor and
  the `EditPresentation` AI tool.
- `src/model.rs` + `src/opc.rs` + `src/xml.rs`: the part/model/XML layers
  edits and rendering both go through.
- `src/wasm.rs`: the wasm-bindgen API surface for the browser worker.

## Scope

- Owns: `.pptx` parsing, the editable presentation model, rendering,
  editing, collaboration mapping, and fidelity scoring.
- Not here: the browser worker that hosts this engine →
  `apps/web/src/lib/core/pptx-engine`; AI tool wiring → `documents`.

## Boundaries

- Used by: `docx_engine` (shared containers/fonts/rasterizer), `documents`
  (AI tools), `services/convert_service`.

## Recipes

- Add an edit operation: `src/edit/ops.rs` (variant + schema; new types
  derive both `schemars::JsonSchema` under `schema` and `utoipa::ToSchema`
  under `openapi`, which the storage routes and SDK types use) →
  `src/edit.rs`/the relevant `src/edit/<area>.rs` (apply logic) →
  `src/edit/test.rs` → corpus round-trip check.
- Add a render feature: `src/model/` (data) → `src/render/` (scene/paint) →
  `src/render/test.rs` + the corpus baseline (`tests/corpus/README.md`).
- Change a type the browser reads or sends (outlines, ops, results): every
  serde wire type also derives `specta::Type` under `typescript`; then run
  `just gen-pptx-engine-types` in `apps/web`. Never edit
  `apps/web/src/lib/core/pptx-engine/generated/types.ts` by hand.
- A closed set of names an outline reports is an enum in
  `src/inspect/names.rs` with an `Unrecognized(String)` variant, never a
  `String` or a parse that drops an unknown name.

## Checks

- `cargo test -p pptx_engine` (`SQLX_OFFLINE` unset) — includes the corpus
  regression test against `tests/corpus/baseline.json`.
- `cargo test -p pptx_engine --features cli` for the `pptx_corpus` CLI.
- `just build-pptx-engine-wasm` (from `apps/web`) for the wasm build.

## Related

- Docs: `README.md`, `tests/corpus/README.md`
