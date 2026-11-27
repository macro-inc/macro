# database_webhooks_core

## What it is

Part of `database_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns payload mapping, token operations, and live creator-access policy over ports.
- Compatibility `inbound` and `postgres` features activate no adapters here.

## Checks

- `cargo check -p database_webhooks_core --all-features --tests`
- `cargo test -p database_webhooks_core --all-features`
