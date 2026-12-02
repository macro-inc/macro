# feature_flags_outbound

## What it is

Part of `feature_flags` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `feature_flags_core`.
- Used by: the `feature_flags` facade and composition roots.

## Checks

- `cargo check -p feature_flags_outbound --all-features --tests`
