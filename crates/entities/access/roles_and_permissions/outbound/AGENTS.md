# roles_and_permissions_outbound

The outbound adapters behind the core's ports: storage, queues and external clients. Family guide: [the group index](../../../AGENTS.md).

## Map

- `pgpool`: Implementation for repositories using pgpool

## Scope

- Owns SQLx persistence, `fixtures/`, and storage-error conversion.
- Preserve `RowNotFound` as `UserDoesNotExist`; other storage errors retain
  their original payload.

## Checks

- `cargo test -p roles_and_permissions_outbound` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.
