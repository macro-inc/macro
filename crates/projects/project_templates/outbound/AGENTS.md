# project_templates_outbound

## What it is

Part of `project_templates` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `project_templates_core`.
- Used by: the `project_templates` facade and composition roots.

## Checks

- `cargo check -p project_templates_outbound --all-features --tests`
