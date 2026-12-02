# channel_bots_outbound

## What it is

Part of `channel_bots` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `channel_bots_core`.
- Used by: the `channel_bots` facade and composition roots.

## Checks

- `cargo check -p channel_bots_outbound --all-features --tests`
