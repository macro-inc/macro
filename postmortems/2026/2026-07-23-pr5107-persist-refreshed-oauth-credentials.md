---
pr: 5107
title: "fix(mcp): persist refreshed OAuth credentials"
date: 2026-07-23
area: "mcp"
crates:
  - "document_cognition_service"
  - "import"
  - "mcp_client"
  - "src"
paths:
  - ".sqlx/query-69895e1fdfef3998c26e8b62496504f96dc5d617be95ef79dd541acca264ddb4.json"
  - "Cargo.lock"
  - "crates/import/src/domain/service.rs"
  - "crates/mcp_client/Cargo.toml"
  - "crates/mcp_client/src/domain/models/server.rs"
  - "crates/mcp_client/src/domain/ports.rs"
  - "crates/mcp_client/src/domain/service/mod.rs"
  - "crates/mcp_client/src/domain/service/persisting_credential_store.rs"
  - "crates/mcp_client/src/domain/service/persisting_credential_store/test.rs"
  - "crates/mcp_client/src/domain/service/toolset.rs"
  - "crates/mcp_client/src/outbound/pg_server_repo.rs"
  - "services/document_cognition_service/src/api/stream/chat_message/mod.rs"
  - "services/document_cognition_service/src/api/structured_completion.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): persist refreshed OAuth credentials

[#5107](https://github.com/macro-inc/macro/pull/5107), merged 2026-07-23.

## Symptom

MCP server connections (Linear, Notion, etc.) stopped working roughly one access-token lifetime after connecting, and could only be revived by manually re-authorizing — which then broke again the same way.

Root cause: rmcp refreshes expired access tokens lazily and writes the new credentials to its `CredentialStore`. We seeded a fresh **in-memory** store from the database on every request and dropped it afterwards, so the new credentials — including the provider's **rotated refresh token**, which invalidates the old one — were never persisted. The next request retried the invalidated grant stored in Postgres, the provider rejected it (`invalid_grant`, observed in prod logs as `Grant not found`), and the toolset was silently skipped from then on.

Secondary issue: the `add_server` upsert overwrote `credentials` with NULL on conflict, so re-adding an existing server wiped its stored grant.

## Root cause

_not recorded_

## Fix

- **`PersistingCredentialStore`** (new): an rmcp `CredentialStore` that serves reads from memory and writes every `save()` through to `McpServerStore`, so refreshed/rotated tokens persist across requests. Persist failures are logged and swallowed (a DB blip never breaks a live connection); `clear()` stays session-local; `seed()` loads stored creds without a redundant write.
- `McpConnector::connect` / `McpToolSet::new` / `CombinedToolSet::new` now take the server store; DCS call sites pass the existing `Arc<PgServerRepo>`.
- Upsert now uses `credentials = COALESCE(EXCLUDED.credentials, mcp_servers.credentials)` so re-adding a server can't wipe a valid grant.

## How it was found

_not recorded_

## Prevention

- New unit tests: seed-doesn't-persist, save-writes-through, save-survives-store-failure, clear-is-session-local (`cargo test -p mcp_client` — 4/4 pass).
- `cargo test -p document_cognition_service` — pass.
- `.sqlx` cache regenerated via `cargo sqlx prepare --workspace`; offline (`SQLX_OFFLINE=true`) check passes for both crates; clippy + fmt clean.

## Prior art

_not recorded_
