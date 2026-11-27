# stream_outbound

## What it is

Part of `stream` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `stream_core`.
- Used by: the `stream` facade and composition roots.

## Checks

- `cargo check -p stream_outbound --all-features --tests`
