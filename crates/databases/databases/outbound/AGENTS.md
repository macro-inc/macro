# databases_outbound

## What it is

Part of `databases` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `databases_core`.
- Used by: the `databases` facade and composition roots.

## Scope

- Owns SQLx stores, liveness publishing, `wiring`, and `backfill` execution.
- Normal wrappers retain adapter paths and test declarations; `*_body.rs`
  implementations are also compiled by core's private inverse-replay test.
- Shared Rust fixture helpers seed exactly the same data for both test owners;
  outbound retains its own extra definition metadata and assertions.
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
