# properties_core

## What it is

Part of `properties` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

## Domain contracts

- `model.rs` owns the typed property receipts and canonical target keys;
  `service_impl.rs` owns validation, permissions and post-commit events.
- `error::InvalidStoredPropertyValue` is the same hidden marker returned by
  persistence adapters and inspected by the service; do not duplicate it.
- Repository adapters build `EntityPropertyOptionSelection` through
  `from_persistence`; the receipt remains private and is omitted from responses.
- `tag_color::TagColor` is re-exported by the facade without a second type;
  `ai_tools` enables its JSON schema, and `mock` exposes port mocks.

- Entity-access receipts and broker events use the canonical `entity_access_core`
  (`ports`) and `macro_event_broker_core` contracts with defaults disabled.
  Adapter and composition activation remains outside this core.
- Activity event mappings use the same ungated `activity_core` models with
  defaults disabled; delivery and consumer features stay on adapter edges.

## Checks

- `cargo check -p properties_core --all-features --tests`
