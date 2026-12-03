# channels_core

## What it is

Part of `channels` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Event envelopes and broker ports come from `macro_event_broker_core`; keep
  adapter activation separate in dev-dependencies and composition roots.

- Message contracts and envelopes come from `messages_core`; its `broker`
  feature includes ports without activating `messages_outbound`. Keep delivery
  adapter activation at composition roots.

- Depends on: nothing in the family. `channel_types` owns the two shared
  channel enums re-exported by `models`; only adapters enable
  their SQLx derives.
- `src/soup.rs` owns conversions of local channel domain models into Soup.
- Used by: the other layers of the family and callers that need its models or ports.

## Checks

- `cargo check -p channels_core --all-features --tests`
