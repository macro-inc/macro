# import_notion_core

## What it is

Part of `import_notion` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Checks

- `cargo check -p import_notion_core --all-features --tests`

## Current source boundary

- Owns the original model, ports, inventory, and column/cell mapping.
- No connector or HTTP transport belongs in this core.
- `databases_types` remains the existing cell vocabulary dependency; resolved
  transitive purity is a separate gate, not established by this source split.
