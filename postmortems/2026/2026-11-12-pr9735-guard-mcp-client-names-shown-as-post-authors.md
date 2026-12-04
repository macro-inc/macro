---
pr: 9735
title: "fix(mcp): guard MCP client names shown as post authors"
date: 2026-11-12
area: "mcp"
crates:
  - "ai_toolset"
  - "mcp_auth_proxy"
paths:
  - "crates/ai_toolset/src/caller.rs"
  - "services/mcp_auth_proxy/Cargo.toml"
  - "services/mcp_auth_proxy/README.md"
  - "services/mcp_auth_proxy/src/domain.rs"
  - "services/mcp_auth_proxy/src/domain/access_token_clients.rs"
  - "services/mcp_auth_proxy/src/domain/access_token_clients/test.rs"
  - "services/mcp_auth_proxy/src/domain/client_name.rs"
  - "services/mcp_auth_proxy/src/domain/client_name/test.rs"
  - "services/mcp_auth_proxy/src/domain/service.rs"
  - "services/mcp_auth_proxy/src/domain/service/test.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router.rs"
  - "services/mcp_auth_proxy/src/inbound/axum_router/test.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): guard MCP client names shown as post authors

[#9735](https://github.com/macro-inc/macro/pull/9735), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Since #9360, the name an MCP client sends at OAuth dynamic client registration becomes the author label on what it writes ("<name> · Agent"). Registration is open, so any client could call itself "Macro" or "Security Team", or slip bidi, zero-width or mention characters into the label.

MACRO-4604

## Fix

- `ClientName` (`services/mcp_auth_proxy/src/domain/client_name.rs`) keeps only ASCII letters, digits, spaces and plain punctuation, collapses whitespace and caps the name at 64 characters. Control, bidi, zero-width, lookalike (non-ASCII) and mention characters (`<>@#[]` etc.) are dropped.
- Only names that are Macro's own are refused: "Macro", "Macro AI", "Macro Agent", "Macro Team", "Macro Support", "Macro Security", and the first-party Macro bots' names and handles from `bot_id`. They are matched as a whole name, ignoring case, spaces and punctuation, so a name that only mentions Macro, such as "Claude Code (macro)" from our setup docs, is accepted. Cursor and Codex are first-party bots but also real client names, so they stay usable.
- The consent screen from #9385 shows the stored name through the same `ClientName` rules, instead of its own separate cleanup.
- `/register` returns 400 for a reserved name and stores the normalized one. A client with no usable name registers as "MCP client".
- The token-to-client read applies the same rules, so registrations stored before this are shown normalized, or unnamed if reserved.
- README and the `ToolCaller` doc describe the rules.

Product calls:
- Reserved names are rejected at registration, not prefixed. Charset and length problems are fixed silently so real clients keep connecting.
- The name is limited to ASCII so lookalike letters can't get around the reserved-name check. Client names in use today are ASCII.
- The task's optional idea of recording which connection wrote each post is out of scope. Posts already show the Agent badge and the acting user, and the user can disconnect the client.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
