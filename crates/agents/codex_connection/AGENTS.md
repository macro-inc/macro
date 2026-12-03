# codex_connection

## What it is

Part of agent sessions: owner-bound Codex OAuth connections — durable
device login and encrypted credential storage/rotation for hosted Codex
sessions.

## Start here

- `core/src/lib.rs` + `core/src/service.rs`: connection lifecycle policy
  (`ConnectionError`, `ConnectionServiceImpl`) independent of HTTP/Postgres/KMS.
- `outbound/src/postgres.rs`: owner transaction locking and encrypted state
  persistence.
- `outbound/src/cipher.rs`: AWS KMS envelope encryption for OAuth payloads.

## Scope

- Owns: per-owner Codex connection state, login-attempt tracking, and the
  encrypted-at-rest persistence of that state.
- Not here: the OpenAI cloud-task client and ACP session itself →
  `crates/agents/codex_cloud_agents` (this crate depends on it for `CloudId`,
  `Credentials`, `Environment`, `Secret`).

## Boundaries

- Depends on: `codex_cloud_agents` (domain types), `macro_user_id`.
- Used by: `agent_harness`, `authentication_service`, `agent_harness_service`.

## Recipes

- Add a connection-lifecycle rule (e.g. a new error case or transition):
  `core/src/lib.rs` → `core/src/service.rs` → its `test.rs`.
- Change persisted connection state: `outbound/src/postgres.rs` →
  `outbound/src/postgres/test.rs` (uses `macro_db_migrator` as a dev-dependency).

## Checks

- `cargo test -p codex_connection_core -p codex_connection_outbound` (`SQLX_OFFLINE` unset).

## Gotchas

- `ConnectionError` variants intentionally never carry credentials or
  provider response bodies — don't add an error case that does.
- `#![deny(missing_docs)]` applies to every public item.

## Related

- Rules: `.agents/rules/rust/architecture.md`, `.agents/rules/rust/db.md`,
  `.agents/rules/rust/security.md`
