# activity_core

## What it is

Part of `activity` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

Current project/CRM visibility, raw cursor handling, activity policy and realtime
orchestration stay here behind ports. Broker event contracts come from
`macro_event_broker_core`; consumer features must not activate its transport
in core.

## Checks

- `cargo check -p activity_core --all-features --tests`

- `cargo test -p activity_core --all-features`.
