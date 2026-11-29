# databases_core

## What it is

Part of `databases` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns models, typed operation planning, journal/undo policy, and access ports.
- Event contracts come from `macro_event_broker_core`; test providers retain
  their own dev-only facade dependency for canonical shared source.
- `cell_has_value` is the shared pure required-column predicate.
- `inverse_replay_test` compiles canonical providers and fixtures only under
  `test` + `postgres` + `gateway`; provider dependencies are dev-only. The
  assembly uses the shared no-op publisher. Connection gateway publishing,
  folder removal and derived-column backfill stay in the outbound adapter.
- Keep `apply_batch` private. The single real-Postgres inverse regression runs
  here with the same core type identities and its original assertions.

## Checks

- `cargo check -p databases_core --all-features --tests`
- `cargo test -p databases_core --all-features` with `SQLX_OFFLINE` unset
  against a verified, dedicated MacroDB instance for inverse replay.

Activity models use `activity_core` with defaults disabled; the canonical
PostgreSQL provider assembly retains its original Activity adapter dev
dependency for the existing inverse-replay regression.
