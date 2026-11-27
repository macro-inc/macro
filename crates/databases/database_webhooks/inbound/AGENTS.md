# database_webhooks_inbound

## What it is

Part of `database_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `database_webhooks_core`.
- Used by: the `database_webhooks` facade and composition roots.

## Scope

- Owns credential extraction, program rejection, and transport-local error mapping.
- Database failures delegate to the database adapter's canonical HTTP wrapper.

## Checks

- `cargo check -p database_webhooks_inbound --all-features --tests`
- `cargo test -p database_webhooks_inbound --all-features`
