# entity_access_core

## What it is

Part of `entity_access` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family; SQLx mappings belong to outbound.
- Disable `entity_access_management_types` defaults in core; within the family,
  only outbound enables its `db` feature.
- `src/receipts.rs` owns fixed internal-service permission representations and
  recorded-owner comparison/minting. Preserve the historical generic-marker
  bypass only for these paths; ordinary resolved permissions use `try_new`.
- Use checked construction as the sole requirement evaluation for each resolved
  grant; keep the public-form View precheck before its lookup.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p entity_access_core --all-features --tests`
