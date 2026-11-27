# database_webhooks_outbound

## What it is

Part of `database_webhooks` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `database_webhooks_core`.
- Used by: the `database_webhooks` facade and composition roots.

## Scope

- Owns SQLx webhooks storage, tables adapter, and host-supplied service wiring.
- The real end-to-end test runs here; preserve its recursion limit and fixtures.

## Checks

- `cargo check -p database_webhooks_outbound --all-features --tests`
- `cargo test -p database_webhooks_outbound --all-features`
  with `SQLX_OFFLINE` unset against a verified, dedicated MacroDB instance.
