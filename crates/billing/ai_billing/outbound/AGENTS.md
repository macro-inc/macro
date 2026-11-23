# ai_billing_outbound

## What it is

Part of `ai_billing` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `ai_billing_core`.
- Used by: the `ai_billing` facade and composition roots.

## Checks

- `cargo check -p ai_billing_outbound --all-features --tests`
