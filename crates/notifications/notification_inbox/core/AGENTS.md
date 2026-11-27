# notification_inbox_core

## What it is

Part of `notification_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No direct adapter I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p notification_inbox_core --all-features --tests`
