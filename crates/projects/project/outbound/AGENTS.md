# project_outbound

## What it is

Part of `project` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `project_core`.
- Used by: the `project` facade and composition roots.

- `src/pg_initiative_repo/sql_types.rs` owns the private database access-level
  codec. Public signatures and policy use the domain permission type.
- Convert decoded rows before policy or public returns; keep SQL type names
  and query text unchanged.

## Checks

- `cargo check -p project_outbound --all-features --tests`
