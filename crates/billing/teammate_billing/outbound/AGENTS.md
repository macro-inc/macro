# teammate_billing_outbound

## What it is

Part of `teammate_billing` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `teammate_billing_core`.
- Used by: the `teammate_billing` facade and composition roots.

## Checks

- `cargo check -p teammate_billing_outbound --all-features --tests`
