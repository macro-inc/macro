# channel_labels_inbound

## What it is

Part of `channel_labels` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `channel_labels_core`.
- Used by: the `channel_labels` facade and composition roots.

## Checks

- `cargo check -p channel_labels_inbound --all-features --tests`
