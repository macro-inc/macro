# import_tracker_core

## What it is

Part of `import_tracker` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p import_tracker_core --all-features --tests`

## Contract

- Owns the existing source-neutral `model` declarations and read ports.
- No connector, transport, or provider dependency belongs in the core.
