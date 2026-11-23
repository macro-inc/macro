# github_pull_requests_core

## What it is

Part of `github_pull_requests` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: `foreign_entity_core` models and ports, with defaults disabled;
  no adapter in this family.
- Broker envelopes and the publisher use `macro_event_broker_core` ports.
- Use filter AST types with `item_filters` native defaults disabled.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p github_pull_requests_core --all-features --tests`
