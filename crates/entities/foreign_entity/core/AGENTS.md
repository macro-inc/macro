# foreign_entity_core

## What it is

Part of `foreign_entity` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the other layers of the family and callers that need its models or ports.

## Scope

- Owns foreign-entity models and lookup visibility policy over access ports.
- `models` is always available; `ports` exposes ports, `service` adds use cases.
- `inbound` enables schema derives while retaining pure filter/access types.

## Checks

- `cargo check -p foreign_entity_core --all-features --tests`
- `cargo test -p foreign_entity_core --all-features`
