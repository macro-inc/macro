# roles_and_permissions_core

## What it is

Part of `roles_and_permissions` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Scope

- Owns role and permission models plus subscription role policy.
- `model`, `port` and `service` are available from the core package.

## Checks

- `cargo check -p roles_and_permissions_core --all-features --tests`
- `cargo test -p roles_and_permissions_core`
