# roles_and_permissions_outbound

## What it is

Part of `roles_and_permissions` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `roles_and_permissions_core`.
- Used by: the `roles_and_permissions` facade and composition roots.

## Scope

- Owns SQLx persistence, `fixtures/`, and storage-error conversion.
- Preserve `RowNotFound` as `UserDoesNotExist`; other storage errors retain
  their original payload.

## Checks

- `cargo check -p roles_and_permissions_outbound --all-features --tests`
- `cargo test -p roles_and_permissions_outbound` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.
