# import_inbound

## What it is

Part of `import` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `import_core`.
- Used by: the `import` facade and composition roots.

## Checks

- `cargo check -p import_inbound --all-features --tests`
