# native_app_service_outbound

## What it is

Part of `native_app_service` (see [the family's AGENTS.md](../AGENTS.md)): the outbound adapters behind the core's ports: storage, queues and external clients.

## Boundaries

- Depends on: `native_app_service_core`.
- Used by: the `native_app_service` facade and composition roots.

## Checks

- `cargo check -p native_app_service_outbound --all-features --tests`
