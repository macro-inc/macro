# messages_core

## What it is

Part of `messages` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No direct adapter I/O.

## Boundaries

- Depends on: `entity_access_core` contracts and `macro_event_broker_core`
  envelopes under `broker`; authorization and notification policy stay here.
- The local `notification` module is policy, not the external delivery adapter.
- Timeline selection uses `activity_core` shared types with defaults disabled;
  it adds no reads or transport feature.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p messages_core --all-features --tests`
