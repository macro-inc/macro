# agent_fold_inbound

## What it is

Wire envelopes and wasm-bindgen glue around `agent_fold_core`'s vocabulary.
The facade keeps the original `agent_fold::inbound` alias.

## Start here

- `src/wire.rs`: browser/HTTP wire messages and their derived schemas.
- `src/wasm.rs`: browser fold entry points, compiled only for wasm32.

## Boundaries

- Depends inward on `agent_fold_core`; folding policy stays in the core.
- Keep the browser-safe dependency chain and Hakari exclusion intact.

## Checks

- `cargo test -p agent_fold_inbound --lib`.
- `cargo check -p agent_fold_inbound --target wasm32-unknown-unknown --no-default-features`.
