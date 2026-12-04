# import_drive_outbound

## What it is

Part of `import_drive` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `import_drive_core`.
- Used by: composition roots (`agent_tools`, `agent_harness_service`).

## Checks

- `cargo test -p import_drive_outbound`
