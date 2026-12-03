# notification_inbox_core

## What it is

Part of `notification_inbox` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No direct adapter I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p notification_inbox_core --all-features --tests`
