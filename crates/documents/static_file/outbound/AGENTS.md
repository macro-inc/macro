# static_file_outbound

## What it is

Part of `static_file` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `static_file_core`.
- Used by: the `static_file` facade and composition roots.

## Checks

- `cargo check -p static_file_outbound --all-features --tests`
