# foreign_entity_core

The domain: models, ports and services. No I/O. Family guide: [`foreign_entity`](../AGENTS.md).

## Map

- `models`: Domain models for foreign entity records.
- `ports`: Port definitions for the foreign entity domain.
- `service`: Foreign entity service implementation.

## Scope

- Owns foreign-entity models and lookup visibility policy over access ports.
- `models` is always available; `ports` exposes ports, `service` adds use cases.
- `inbound` enables schema derives while retaining pure filter/access types.

## Checks

- `just rust-test -p foreign_entity_core --all-features`
