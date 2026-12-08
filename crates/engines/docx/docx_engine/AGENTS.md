# docx_engine

The `.docx` engine behind the web DOCX editor, native and WebAssembly. Read
`README.md` first: design, directory map, fidelity numbers and known gaps. The
shared Office foundation lives in `crates/engines/pptx/pptx_engine`.

- `#![deny(missing_docs)]`: every public item needs a doc comment.
- Content the engine doesn't interpret is kept as opaque XML and written back
  unchanged: don't drop unknown attributes or children while editing a block.
- After a native change, rebuild the wasm bundle from `apps/web`:
  `just build-docx-engine-wasm` (or `just ensure-docx-engine-wasm` if stale).
- Fidelity scoring: `cargo run -p docx_native_engine --bin docx_corpus --features cli`
  (`tests/corpus/README.md`).
- `collab::loro` (feature `loro`, native only; never enable it in the wasm
  build) is the server's side of the web's
  `block-write/core/docx-loro.ts`. Change both together, then regenerate the
  test fixtures with the web's own code: `scripts/loro_fixtures.ts`.
