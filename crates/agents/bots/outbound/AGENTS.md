# bots_outbound

## What it is

Part of `bots` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `bots_core`.
- Used by: the `bots` facade and composition roots.

## Checks

- `cargo check -p bots_outbound --all-features --tests`
