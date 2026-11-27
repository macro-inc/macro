# granola_sync_outbound

## What it is

Part of `granola_sync` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `granola_sync_core`.
- Used by: the `granola_sync` facade and composition roots.

- Connector adapters retain the unified connector facade contract, including
  its shared fake for adapter and reconciliation tests.

## Checks

- `cargo check -p granola_sync_outbound --all-features --tests`
