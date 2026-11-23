# foreign_entity_inbound

## What it is

Part of `foreign_entity` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `foreign_entity_core`.
- Used by: the `foreign_entity` facade and composition roots.

## Scope

- Owns routes, identity extraction, and `ForeignEntityApiError` HTTP mapping.
- Preserve wildcard external IDs and indistinguishable inaccessible/missing
  lookup responses; core owns visibility decisions.

## Checks

- `cargo check -p foreign_entity_inbound --all-features --tests`
- `cargo test -p foreign_entity_inbound --all-features`
