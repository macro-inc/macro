# teammate_work_log_core

## What it is

Part of `teammate_work_log` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p teammate_work_log_core --all-features --tests`
