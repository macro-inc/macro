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
source: enriched
---

# fix(mcp): persist refreshed OAuth credentials

[#5107](https://github.com/macro-inc/macro/pull/5107), merged 2026-07-23.

## Symptom

MCP connections stopped working after their access token expired and had to be reauthorized.

## Root cause

The per-request in-memory rmcp store discarded refreshed credentials, including rotated refresh tokens. The add-server upsert also cleared credentials on conflict.

## Fix

Use `PersistingCredentialStore` to write refreshed credentials through to `McpServerStore` while serving reads from memory. Preserve stored credentials when a server is re-added.

## How it was found

Provider logs reported an invalid grant after token refresh.

## Prevention

`mcp_client/src/domain/service/persisting_credential_store/test.rs` exercises persistence and behavior when the backing store fails.

## Prior art

None found.
