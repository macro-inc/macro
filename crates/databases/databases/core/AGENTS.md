# databases_core

## What it is

Part of `databases` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns models, typed operation planning, journal/undo policy, and access ports.
- Event contracts come from `macro_event_broker_core`.
- `cell_has_value` is the shared pure required-column predicate.
- Keep `apply_batch` private. The real-Postgres inverse-replay regression
  lives in the outbound journal tests and reaches it through the
  `#[doc(hidden)]` `apply_batch_for_test` behind `test-utils`
  (`src/service/test_access.rs`). The core has no Postgres or outbound
  dependency, not even a dev-dependency.

## Checks

- `cargo check -p databases_core --all-features --tests`
- `cargo test -p databases_core --all-features`

Activity models use `activity_core` with defaults disabled.
