# brain_gateway_inbound

## What it is

Part of `brain_gateway` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `brain_gateway_core`.
- Used by: the `brain_gateway` facade and composition roots.

## Checks

- `cargo check -p brain_gateway_inbound --all-features --tests`
