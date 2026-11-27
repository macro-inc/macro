# folder_core

## What it is

Part of `folder` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Broker events and ports come from `macro_event_broker_core`; Kafka adapters
  stay in composition roots.

- Depends on: `activity_core` and `entity_access_core` models, and
  `entity_access_management_core` with `ports`; no adapter in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.
- Keep repository integration tests in `../outbound/`; core tests use port fakes.

## Checks

- `cargo check -p folder_core --all-features --tests`
