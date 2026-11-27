# entity_registry_inbound

## What it is

Part of `entity_registry` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `entity_registry_core`.
- Used by: the `entity_registry` facade and composition roots.

## Scope

- Owns principal extraction and the original forbidden response mapping.
- Core resolves owner/principal policy; no constructor or receipt is widened.

## Checks

- `cargo check -p entity_registry_inbound --all-features --tests`
- `cargo test -p entity_registry_inbound --all-features`
