# forms_inbound

## What it is

Part of `forms` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `forms_core`.
- Used by: the `forms` facade and composition roots.

## Checks

- `cargo check -p forms_inbound --all-features --tests`
