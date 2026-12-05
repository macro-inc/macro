# entity_access_management_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`entity_access_management`](../AGENTS.md).

## Boundaries

  SQLx. The database utilities enable the shared source-type SQLx traits.

## Scope

- Owns grant propagation transactions and `fixtures/`; preserve guard ordering
  and the refusal check before deleting old grants.

## Checks

- `cargo test -p entity_access_management_outbound` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.
