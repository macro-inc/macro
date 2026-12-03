# entity_access_management_core

## What it is

Part of `entity_access_management` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Scope

- Keeps service validation and orchestration behind repository ports; no I/O.
- The core package exposes the repository/service traits and implementation.

## Checks

- `cargo check -p entity_access_management_core --all-features --tests`
- `cargo test -p entity_access_management_core`
