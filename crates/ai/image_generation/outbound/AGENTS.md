# image_generation_outbound

## What it is

Part of `image_generation` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `image_generation_core`.
- Used by: the `image_generation` facade and composition roots.

## Checks

- `cargo check -p image_generation_outbound --all-features --tests`
