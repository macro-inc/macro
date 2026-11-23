# ai_billing_inbound

## What it is

Part of `ai_billing` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `ai_billing_core`.
- Used by: the `ai_billing` facade and composition roots.

## Checks

- `cargo check -p ai_billing_inbound --all-features --tests`
