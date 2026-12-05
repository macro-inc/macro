# access_requests_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [`access_requests`](../AGENTS.md).

## Map

- `postgres`: Postgres transactions and durable delivery leases.

## Scope

- Owns serialized transactions, event leases, trace context, and SQLx conversion.
- Preserve guard ordering and atomic state/event writes.
- The inbound package owns the workflow test and its fixtures.

## Checks

- `cargo test -p access_requests_outbound`
- `cargo test -p access_requests_core -p access_requests_inbound -p access_requests_outbound` with `SQLX_OFFLINE` unset against a verified,
  dedicated MacroDB instance for the workflow integration suite.
