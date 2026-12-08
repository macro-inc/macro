# database_webhooks_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`database_webhooks`](../AGENTS.md).

## Map

- `databases_tables`: A webhook's table through the databases domain service, so its inserts keep that service's validation, journal…
- `pg_webhooks_repo`: Webhooks in Postgres, `database_webhooks`.
- `wiring`: The one assembly of the webhooks service, over the host's databases service and entity access.

## Scope

- Owns SQLx webhooks storage, tables adapter, and host-supplied service wiring.
- The real end-to-end test runs here; preserve its recursion limit and fixtures.

## Checks

- `cargo test -p database_webhooks_outbound --all-features`
  with `SQLX_OFFLINE` unset against a verified, dedicated MacroDB instance.
