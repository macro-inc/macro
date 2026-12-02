# databases_outbound

## What it is

Part of `databases` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `databases_core`.
- Used by: the `databases` facade and composition roots.

## Scope

- Owns SQLx stores, liveness publishing, `wiring`, and `backfill` execution.
- `pg_databases_repo/test/journal/inverse_replay.rs` replays each change's
  inverse against Postgres through core's `apply_batch_for_test`
  (`databases_core/test-utils`, dev-only).
- Core includes no other adapter test suite. Keep SQL and fixture bytes intact
  when moving source or resources across manifests.

- `pg_databases_repo/sharing.rs` keeps its SQLx access-level codec private and
  maps reads back to the original domain enum before returning through ports.
  The existing core regression compiles that same canonical adapter source.

- Existing PostgreSQL test reads use the same adapter codec, then convert to
  domain permissions before their assertions. Keep SQL aliases and checks intact.

## Checks

- `cargo check -p databases_outbound --all-features --tests`
- `cargo test -p databases_outbound --all-features` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance.
