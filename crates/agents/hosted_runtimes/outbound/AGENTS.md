# hosted_runtimes_outbound

## What it is

Part of `hosted_runtimes` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `hosted_runtimes_core`.
- Used by: the `hosted_runtimes` facade and composition roots.

## Checks

- `cargo check -p hosted_runtimes_outbound --all-features --tests`
