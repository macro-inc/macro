# static_file_inbound

## What it is

Part of `static_file` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `static_file_core`.
- Used by: the `static_file` facade and composition roots.

## Checks

- `cargo check -p static_file_inbound --all-features --tests`
