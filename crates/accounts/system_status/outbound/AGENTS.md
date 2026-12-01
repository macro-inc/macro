# system_status_outbound

## What it is

Part of `system_status` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `system_status_core`.
- Used by: the `system_status` facade and composition roots.

## Checks

- `cargo check -p system_status_outbound --all-features --tests`
