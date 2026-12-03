# account_manager_inbound

## What it is

Part of `account_manager` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `account_manager_core`.
- Used by: composition roots.

## Checks

- `cargo check -p account_manager_inbound --all-features --tests`
