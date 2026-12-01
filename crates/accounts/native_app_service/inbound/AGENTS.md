# native_app_service_inbound

## What it is

Part of `native_app_service` (see [the family's AGENTS.md](../AGENTS.md)): the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.

## Boundaries

- Depends on: `native_app_service_core`.
- Used by: the `native_app_service` facade and composition roots.

## Checks

- `cargo check -p native_app_service_inbound --all-features --tests`
