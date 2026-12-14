# agent_fold_core

The pure protocol-log vocabulary and fold. Models, ports and folding policy have no persistence or transport implementation. Family guide: [`agent_fold`](../AGENTS.md).

## Map

- `fold`: Collapsing a protocol log into messages.
- `harness`: Harness-specific `_meta` and raw-input extraction.
- `ingestion`: Durable snapshot and live-row ingestion around the append-only protocol fold.
- `lifecycle`: A fold that also reports what each frame meant for the turn.
- `log`: The raw log vocabulary the fold consumes.
- `model`: The renderable message vocabulary.
- `model_selection`: Projection of ACP model configuration into domain model choices.
- `ports`: The driving query port and the driven log-source port.
- `service`: The domain service answering queries by folding on read.
- `session_config`: Agent-advertised session settings projected out of ACP.
- `speculation`: Unconfirmed client actions folded on a fork of the confirmed history.
- `transcript`: Native transcript normalization contract.

## Start here

- `src/fold.rs`: total fold over protocol frames.
- `src/model_selection.rs`: pure projection into model choices.
- `src/log.rs`, `src/model.rs`, `src/ports.rs`: frames, rendered messages and ports.
- `src/testing.rs`, `fixtures/`: in-memory test support and recorded inputs.

## Boundaries

- `test-utils` exposes reusable in-memory support.
- Keep this crate and its dependency chain browser-safe: it is excluded from
  Hakari alongside the inbound crate.
- Do not alter captured recordings or snapshot payloads when moving modules.

## Checks

- `just rust-test -p agent_fold_core --lib`.
- `just rust-check -p agent_fold_core --target wasm32-unknown-unknown --no-default-features`.
