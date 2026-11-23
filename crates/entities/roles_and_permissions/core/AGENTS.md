# roles_and_permissions_core

## What it is

Part of `roles_and_permissions` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns role and permission models plus subscription role policy.
- `model` is always available; feature `ports` exposes `port` and `service`.

## Checks

- `cargo check -p roles_and_permissions_core --all-features --tests`
- `cargo test -p roles_and_permissions_core`
