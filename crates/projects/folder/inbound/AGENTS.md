# folder_inbound

## What it is

Part of `folder` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `folder_core`.
- Used by: the `folder` facade and composition roots.

## Checks

- `cargo check -p folder_inbound --all-features --tests`
