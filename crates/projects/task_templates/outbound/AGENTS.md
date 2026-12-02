# task_templates_outbound

## What it is

Part of `task_templates` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `task_templates_core`.
- Used by: the `task_templates` facade and composition roots.

## Checks

- `cargo check -p task_templates_outbound --all-features --tests`
