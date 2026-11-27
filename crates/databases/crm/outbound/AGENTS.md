# crm_outbound

## What it is

Part of `crm` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `crm_core`; SQLx `CrmPermissionRole` is an adapter-private
  same-name mirror with exhaustive conversion to the canonical domain type.
- SQL file paths are relative to this package; preserve SQL and fixture bytes.
- `test_receipts` is test-only: it binds existing typed internal capabilities
  through checked core factories using a fake entity-access port.
- DEV-only inbound features follow the original axum/AI-tool test vectors.
- Used by: the `crm` facade and composition roots.

## Checks

- `cargo check -p crm_outbound --all-features --tests`
