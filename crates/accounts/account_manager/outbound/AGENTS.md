# account_manager_outbound

## What it is

Part of `account_manager` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `account_manager_core`.
- Used by: composition roots.

## Checks

- `cargo check -p account_manager_outbound --all-features --tests`
