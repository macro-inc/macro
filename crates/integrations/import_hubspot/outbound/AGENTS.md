# import_hubspot_outbound

## What it is

Part of `import_hubspot` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_hubspot_core`.
- Used by: the `import_hubspot` facade and composition roots.

## Checks

- `cargo check -p import_hubspot_outbound --all-features --tests`
