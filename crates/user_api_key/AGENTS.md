# user_api_key

Role model for `hex-pattern`; keep it exemplary, change the skill when you change the shape.
Role model for `sqlx-pattern`; keep it exemplary, change the skill when you change the shape.
Role model for `testing-pattern`; keep it exemplary, change the skill when you change the shape.

## What it is

Part of account security — creates, lists, and deletes a user's API keys.
Authenticating a request *with* a key lives in `macro_authorization`, not
here.

## Start here

- `src/domain/service.rs`: create/list/delete operations.
- `src/outbound/pg_user_api_keys_repo.rs`: the `"UserApiKey"` table repository
  (feature `postgres`); also exposes lookup-by-key for `macro_authorization`.
- `src/inbound/axum_router.rs` (feature `inbound`): HTTP routes.

These routes refuse an account manager's credential (`AccountHolderOrInternal`),
whose hash lives in `account_manager_grants` rather than `"UserApiKey"`.

## Scope

- Owns: the `"UserApiKey"` table's lifecycle.
- Not here: validating the `x-macro-user-api-key` header on an incoming
  request → `macro_authorization`.

## Boundaries

- Depends on: `macro_user_id`, `macro_authorization` (feature `inbound`).
- Used by: `services/document_storage_service`,
  `services/authentication_service` (agent setup).

## Gotchas

- `POST /user-api-keys` refuses an agent's program
  (`macro_authorization::is_program_run`, 403): the key would reach the
  model, and is a credential without the program's agent claims.

## Checks

- `cargo test -p user_api_key` (`SQLX_OFFLINE` unset).

## Related

- Rules: `.agents/rules/rust/security.md`
