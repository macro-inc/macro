# entity_registry_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`entity_registry`](../AGENTS.md).

## Map

- `pg_entity_registry_repo`: Pool-backed implementation of `EntityRegistryRepository`.

## Scope

- Owns pool-backed reads and row decoding; owner SQLx traits activate here.
- Transactional write helpers remain in sibling `entity_registry_db_utils`.

## Checks

- `just rust-test -p entity_registry_outbound --all-features` with `SQLX_OFFLINE`
  unset against a verified, dedicated MacroDB instance.
