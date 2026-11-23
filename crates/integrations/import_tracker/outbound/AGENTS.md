# import_tracker_outbound

## What it is

Part of `import_tracker` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_tracker_core`.
- Used by: the `import_tracker` facade and composition roots.

## Checks

- `cargo check -p import_tracker_outbound --all-features --tests`

## Transport and tests

- Keep normal `connectors` API re-exports and the original provider/default
  request outside the pure core. A port-only retarget is not activation parity.
- Keep `connectors` with `test-fakes` in dev-dependencies as well.
- Shared `test_support.rs` stays at the family root for sibling adapter tests.
