# import_tracker_core

## What it is

Part of `import_tracker` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p import_tracker_core --all-features --tests`

## Contract

- Owns the existing source-neutral `model` declarations and read ports.
- No connector, transport, or provider dependency belongs in the core.
- The facade re-exports this one `model` module at the existing domain path.
