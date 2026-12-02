# attention_feed_outbound

## What it is

Part of `attention_feed` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `attention_feed_core`.
- Used by: the `attention_feed` facade and composition roots.

## Checks

- `cargo check -p attention_feed_outbound --all-features --tests`
