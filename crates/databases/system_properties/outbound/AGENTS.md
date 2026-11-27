# system_properties_outbound

## What it is

Part of `system_properties` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Owns PostgreSQL query and error mapping for system properties.
- Time logged is written under the caller's task lock, in the caller's transaction.
- Used by: the `system_properties` facade and composition roots.

## Checks

- `cargo check -p system_properties_outbound --all-features --tests`
