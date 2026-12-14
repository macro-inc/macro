# fig_engine

The `.fig` file engine behind the Design viewer and editor, built natively and
as wasm. `README.md` is the primary guide (format, module map, editing, saving,
collab, the `fig_render` CLI); read it before editing. The web wiring lives in
`apps/web/src/lib/core/fig-engine`.

## Gotchas

- There is no third-party `.fig` data in the repo: tests build files with the
  kiwi encoder in `src/testing.rs`. Never commit a real `.fig` file.
- Fields the model doesn't decode must survive a save byte-for-byte.
- After a model change, regenerate the committed fixtures:
  `just rust-test -p fig_engine --lib write_showcase_fixture -- --ignored` and
  `write_prototype_fixture -- --ignored`; a test fails when they're stale.

## Checks

- After a decode, edit or save change: `cargo run -p fig_engine --features
  cli --release --bin fig_render -- roundtrip FILE.fig…` against local `.fig`
  files.
- Wasm build: `just build-fig-engine-wasm` from `apps/web`.
