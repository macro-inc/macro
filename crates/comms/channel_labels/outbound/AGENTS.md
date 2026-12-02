# channel_labels_outbound

## What it is

Part of `channel_labels` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `channel_labels_core`.
- Used by: the `channel_labels` facade and composition roots.

## Checks

- `cargo check -p channel_labels_outbound --all-features --tests`
