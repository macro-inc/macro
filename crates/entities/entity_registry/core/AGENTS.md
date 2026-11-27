# entity_registry_core

## What it is

Part of `entity_registry` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns owner-grant expansion, principal choice, and registry read ports.
- Authentication facts come from `macro_authorization_core::models`; the
  core never activates credential adapters or extractors.
- Root convenience exports keep the original nominal shared types.
- Compatibility feature aliases `axum` and `postgres` activate no adapters
  or SQLx traits here; the facade and adapters retain those activations.

## Checks

- `cargo check -p entity_registry_core --all-features --tests`
- `cargo test -p entity_registry_core --all-features`
