# rate_limit_outbound

## What it is

Part of `rate_limit` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `rate_limit_core`.
- Used by: the `rate_limit` facade and composition roots.

## Checks

- `cargo check -p rate_limit_outbound --all-features --tests`
