# codex_connection_outbound

## What it is

Part of `codex_connection` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `codex_connection_core`.
- Used by: the `codex_connection` facade and composition roots.

## Checks

- `cargo check -p codex_connection_outbound --all-features --tests`
