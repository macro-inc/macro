# agent_fold_core

## What it is

The pure protocol-log vocabulary and fold, preserving the original
`agent_fold::domain` types through the facade alias. Models, ports and
folding policy have no persistence or transport implementation.

## Start here

- `src/fold.rs`: total fold over protocol frames.
- `src/model_selection.rs`: pure projection into model choices.
- `src/log.rs`, `src/model.rs`, `src/ports.rs`: frames, rendered messages and ports.
- `src/testing.rs`, `fixtures/`: in-memory test support and recorded inputs.

## Boundaries

- `openapi` adds schemas; `test-utils` exposes reusable in-memory support.
- Keep this crate and its dependency chain browser-safe: it is excluded from
  Hakari alongside the existing facade and inbound crate.
- Do not alter captured recordings or snapshot payloads when moving modules.

## Checks

- `cargo test -p agent_fold_core --lib`.
- `cargo check -p agent_fold_core --target wasm32-unknown-unknown --no-default-features`.
