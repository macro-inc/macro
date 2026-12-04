# onboarding

## What it is

Part of the onboarding feature (`/setup`). Tracks one row per user for
whether they are still in the flow, and assembles the state the flow reads
(usable connections, a suggested team domain). Connecting an app during
onboarding does not start an import.

## Start here

- `core/src/lib.rs`: core modules.
- `core/src/service.rs` + `core/src/ports.rs`: flow state transitions and
  the ports they need.
- `outbound/src/pg_onboarding_repo.rs`: the single Postgres adapter.
- `inbound/src/axum_router.rs`: the `/setup` HTTP routes.

## Scope

- Owns: the per-user onboarding flag/state.
- Not here: importing from connected apps → `import`.

## Boundaries

- Depends on: `connectors`, `generic_email_domains`, `macro_authorization`.
- Used by: `services/agent_harness_service`,
  `services/authentication_service` (onboarding deletes its row during
  account deletion).

## Checks

- `cargo test -p onboarding_core -p onboarding_inbound -p onboarding_outbound` (`SQLX_OFFLINE` unset; requires local MacroDB).
- `outbound/tests/service.rs` covers onboarding with the connectors service.

## Gotchas

- Account deletion must delete the `user_onboarding` row explicitly — it is
  not cascaded (see `fix(auth): delete user_onboarding row during account
  deletion`).

## Related

- Rules: `.agents/rules/rust/architecture.md`
