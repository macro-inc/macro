# task_dedup_core

## What it is

Part of `task_dedup` (see [the family's AGENTS.md](../AGENTS.md)): the domain: models, ports and services. No I/O.

## Boundaries

- Depends on: nothing in the family.
- Used by: the facade and the other layers of the family; crates that need only the models and ports.

The document router uses `service::TaskDuplicateDetection` to call the domain
service. The document storage service supplies the concrete adapters.

## Checks

- `cargo check -p task_dedup_core --all-features --tests`
