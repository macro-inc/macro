# universal_input_inbound

## What it is

Part of `universal_input` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `universal_input_core`.
- Used by: the `universal_input` facade and composition roots.

## Checks

- `cargo check -p universal_input_inbound --all-features --tests`
