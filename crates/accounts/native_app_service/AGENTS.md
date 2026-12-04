# native_app_service

## What it is

Part of the native apps (Tauri desktop and iOS). Server-side handlers for
updating them: update checks and version negotiation.

## Start here

- `core/src/lib.rs`, `inbound/src/lib.rs` and `outbound/src/lib.rs`:
  module maps for business logic, HTTP handlers and port implementations.
- `core/src/service.rs` + `core/src/ports.rs`: update-check policy and
  the ports it depends on.
- `inbound/tests/native_app.rs`: service-level tests across the three layers.

## Scope

- Owns: deciding what update (if any) a native app build should receive.
- Not here: building or publishing the app binaries themselves → the native
  app's own release pipeline.

## Boundaries

- Depends on: `macro_env_var` for config.
- Used by: `services/authentication_service` (mounts the router with
  `axum::Router::with_state`).

## Checks

- `cargo test -p native_app_service_core -p native_app_service_inbound -p native_app_service_outbound` (`SQLX_OFFLINE` unset).

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/guardrails.md`
