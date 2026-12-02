# forms_core

## What it is

Part of `forms` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family. Database and entity-access contracts come
  from their owning cores; broker events and ports use `macro_event_broker_core`.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p forms_core --all-features --tests`
- `cargo test -p forms_core --features ports`
- `cargo test -p forms_core --features outbound` (includes the namespace regression).
