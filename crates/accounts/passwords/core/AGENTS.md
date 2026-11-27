# passwords_core

## What it is

Part of `passwords` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p passwords_core --all-features --tests`

The default-off `test-utils` feature exposes the existing adapter benchmark
concurrency helper and a bridge to the existing private request predicate for
shared adapter fixtures. It adds no I/O dependencies; normal builds do not expose it.
