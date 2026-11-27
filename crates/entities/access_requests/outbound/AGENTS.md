# access_requests_outbound

## What it is

Part of `access_requests` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `access_requests_core`.
- Used by: the `access_requests` facade and composition roots.

## Scope

- Owns serialized transactions, event leases, trace context, and SQLx conversion.
- Preserve guard ordering and atomic state/event writes.
- The facade owns `tests/workflow.rs` and its fixtures.

## Checks

- `cargo check -p access_requests_outbound --all-features --tests`
- `cargo test -p access_requests_outbound`
- `cargo test -p access_requests` with `SQLX_OFFLINE` unset against a verified,
  dedicated MacroDB instance for the workflow integration suite.
