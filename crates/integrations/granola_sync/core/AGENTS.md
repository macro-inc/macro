# granola_sync_core

## What it is

Part of `granola_sync` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

- Connector-backed reconciliation tests belong to outbound; core plan tests
  use only scheduling facts and keep the plan private.

## Checks

- `cargo check -p granola_sync_core --all-features --tests`
