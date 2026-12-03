# attention_feed_inbound

## What it is

Part of `attention_feed` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `attention_feed_core`.
- Used by: composition roots.

## Checks

- `cargo check -p attention_feed_inbound --all-features --tests`
