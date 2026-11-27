# access_requests_core

## What it is

Part of `access_requests` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Scope

- Owns reviewer authority, cooldowns, grant transitions, and delivery contracts.
- All modules are ungated; access ports retain their owning nominal types.

## Checks

- `cargo check -p access_requests_core --all-features --tests`
- `cargo test -p access_requests_core`
