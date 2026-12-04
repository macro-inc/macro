# gtm_invite

## What it is

Belongs to growth/GTM tooling: personal, time-limited signup links Macro
staff create for prospects. Redeeming one attributes the new account to the
staff member and carries a promotional first month of Premium through
checkout.

## Start here

- `core/src/service.rs`: create/redeem/revoke/list link lifecycle.
- `core/src/ports.rs` + `core/src/models.rs`: the repo port and link model.
- `inbound/src/axum_router/`: one file per route (`create_link`, `get_offer`,
  `redeem_link`, `resolve_link`, `revoke_link`, `list_links`); `gtm_macro_staff.rs`
  gates routes to Macro staff.
- `outbound/src/pg_gtm_invite_repo.rs`: the Postgres adapter.

## Scope

- Owns: GTM invite link creation, redemption, and the staff dashboard API.
- Not here: checkout's application of the promotional credit, or account
  creation itself.

## Boundaries

- Depends on: `macro_authorization` (axum), `rate_limit` (axum).
- Used by: `services/authentication_service`, which mounts the router in its
  `services/authentication_service/src/api.rs` and lists it in
  `services/authentication_service/src/api/swagger.rs`.

## Recipes

- Add a route: `core/src/ports.rs` (if new repo behavior) →
  `core/src/service.rs` → `inbound/src/axum_router/<name>.rs` →
  `inbound/src/axum_router.rs`.
- Change persistence: `outbound/src/pg_gtm_invite_repo.rs` → its `test.rs`.

## Checks

- `cargo test -p gtm_invite_core -p gtm_invite_inbound -p gtm_invite_outbound` (`SQLX_OFFLINE` unset).
- `nix develop --command just prepare_db` from the repo root after schema changes.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/security.md`
- Skill: `cloud-storage-hexagonal-architecture`
