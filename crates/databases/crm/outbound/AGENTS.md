# crm_outbound

## What it is

Part of `crm` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `crm_core`; SQLx `CrmPermissionRole` is an adapter-private
  same-name mirror with exhaustive conversion to the canonical domain type.
- SQL file paths are relative to this package; preserve SQL and fixture bytes.
- `test_receipts` is test-only: it binds existing typed internal capabilities
  through checked core factories using a fake entity-access port.
- `test-utils` exposes shared database fixtures and the teardown pause point
  to the `crm_http` integration suite.
- The same-family `crm_inbound` dev-dependency supplies the merge AI-tool tests.
- Used by: composition roots.

## Checks

- `cargo check -p crm_outbound --all-features --tests`
