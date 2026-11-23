# ai_usage_inbound

## What it is

Part of `ai_usage` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `ai_usage_core`.
- Used by: the `ai_usage` facade and composition roots.

## Checks

- `cargo check -p ai_usage_inbound --all-features --tests`
