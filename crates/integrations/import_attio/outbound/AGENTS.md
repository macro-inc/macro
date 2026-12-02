# import_attio_outbound

## What it is

Part of `import_attio` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_attio_core`.
- Used by: the `import_attio` facade and composition roots.

## Checks

- `cargo check -p import_attio_outbound --all-features --tests`
