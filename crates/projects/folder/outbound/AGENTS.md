# folder_outbound

## What it is

Part of `folder` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `folder_core`.
- Used by: the `folder` facade and composition roots.

- `src/pg_project_repo/sql_types.rs` owns private database codecs; public
  access levels and link sharing remain the domain declarations.
- Convert decoded rows to domain values before policy, ordering, or public
  returns; keep SQL type names and query text unchanged.

## Checks

- `cargo check -p folder_outbound --all-features --tests`
- `cargo test -p folder_outbound --features service`: PostgreSQL integration
  coverage, including duplication through the public core service and ports.
  Fixtures live in `fixtures/`; SQLX_OFFLINE must be unset and MacroDB available.
