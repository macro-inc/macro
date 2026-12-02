# unfurl_outbound

## What it is

Part of `unfurl` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `unfurl_core`.
- Used by: the `unfurl` facade and composition roots.

## Checks

- `cargo check -p unfurl_outbound --all-features --tests`
