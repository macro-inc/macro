# granola_sync_core

## What it is

Part of `granola_sync` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

- Connector-backed reconciliation tests belong to outbound; core plan tests
  use only scheduling facts and keep the plan private.

## Checks

- `cargo check -p granola_sync_core --all-features --tests`
