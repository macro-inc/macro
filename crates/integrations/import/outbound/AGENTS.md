# import_outbound

## What it is

Part of `import` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_core`.
- Used by: the `import` facade and composition roots.

## Checks

- `cargo check -p import_outbound --all-features --tests`
