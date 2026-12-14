# agent_fold_inbound

Wire envelopes and wasm-bindgen glue around `agent_fold_core`'s vocabulary. Family guide: [`agent_fold`](../AGENTS.md).

## Map

- `wire`: Browser-specific wire envelopes, kept apart from the wasm-bindgen glue so a native binary can derive TypeScrip…
- `wasm`: The wasm-bindgen entry point the web client folds through.

## Start here

- `src/wire.rs`: browser/HTTP wire messages and their derived schemas.
- `src/wasm.rs`: browser fold entry points, compiled only for wasm32.

## Boundaries

- Depends inward on `agent_fold_core`; folding policy stays in the core.
- Keep the browser-safe dependency chain and Hakari exclusion intact.

## Checks

- `just rust-test -p agent_fold_inbound --lib`.
- `just rust-check -p agent_fold_inbound --target wasm32-unknown-unknown --no-default-features`.
