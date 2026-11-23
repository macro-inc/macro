# channels_core

## What it is

Part of `channels` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family. `channel_types` owns the two shared
  channel enums re-exported by `models`; only adapters and the facade enable
  their SQLx derives.
- `src/soup.rs` owns conversions of local channel domain models into Soup.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p channels_core --all-features --tests`
