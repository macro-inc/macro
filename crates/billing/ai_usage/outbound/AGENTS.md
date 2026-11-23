# ai_usage_outbound

## What it is

Part of `ai_usage` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `ai_usage_core`.
- Used by: the `ai_usage` facade and composition roots.

## Checks

- `cargo check -p ai_usage_outbound --all-features --tests`
