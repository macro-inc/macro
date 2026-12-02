# slack_integration_outbound

## What it is

Part of `slack_integration` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `slack_integration_core`.
- Used by: the `slack_integration` facade and composition roots.

## Checks

- `cargo check -p slack_integration_outbound --all-features --tests`
