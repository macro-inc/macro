# foreign_entity_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`foreign_entity`](../AGENTS.md).

## Map

- `pg_foreign_entity_repo`: PostgreSQL repository implementation for foreign entity persistence.

## Scope

- Owns SQLx CRUD and query adapters; native filter traits stay here.

## Checks

- `just rust-test -p foreign_entity_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
