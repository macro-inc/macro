# access_requests_outbound

## What it is

Part of `access_requests` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `access_requests_core`.
- Used by: composition roots.

## Scope

- Owns serialized transactions, event leases, trace context, and SQLx conversion.
- Preserve guard ordering and atomic state/event writes.
- The inbound package owns the workflow test and its fixtures.

## Checks

- `cargo check -p access_requests_outbound --all-features --tests`
- `cargo test -p access_requests_outbound`
- `cargo test -p access_requests_core -p access_requests_inbound -p access_requests_outbound` with `SQLX_OFFLINE` unset against a verified,
  dedicated MacroDB instance for the workflow integration suite.
