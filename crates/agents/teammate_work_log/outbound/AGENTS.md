# teammate_work_log_outbound

## What it is

Part of `teammate_work_log` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `teammate_work_log_core`.
- Used by: the `teammate_work_log` facade and composition roots.

## Checks

- `cargo check -p teammate_work_log_outbound --all-features --tests`
