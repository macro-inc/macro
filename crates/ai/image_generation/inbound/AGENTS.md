# image_generation_inbound

## What it is

Part of `image_generation` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `image_generation_core`.
- Used by: the `image_generation` facade and composition roots.

## Checks

- `cargo check -p image_generation_inbound --all-features --tests`
