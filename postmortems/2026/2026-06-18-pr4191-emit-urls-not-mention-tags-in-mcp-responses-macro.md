---
pr: 4191
title: "fix(mcp): emit URLs not mention tags in MCP responses (macro-1917)"
date: 2026-06-18
area: "mcp"
crates: []
paths:
  - "infra/stacks/mcp-server/Pulumi.dev.yaml"
  - "infra/stacks/mcp-server/Pulumi.prod.yaml"
  - "infra/stacks/mcp-server/index.ts"
  - "rust/cloud-storage/mcp_service/src/main.rs"
  - "rust/cloud-storage/mcp_service/src/tool_service.rs"
  - "rust/cloud-storage/mcp_service/src/tool_service/test.rs"
  - "rust/cloud-storage/prompt/src/lib.rs"
  - "rust/cloud-storage/prompt/src/mcp_item_links.rs"
severity: user-facing
source: backfilled
---

# fix(mcp): emit URLs not mention tags in MCP responses (macro-1917)

[#4191](https://github.com/macro-inc/macro/pull/4191), merged 2026-06-18.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The macro-tools MCP server was steering the model toward Macro's internal `<m-document-mention>` markup. That markup only renders inside the Macro app; in an MCP client it shows up as raw text. This makes the MCP "prompt format wrong" (macro-1917).

This PR updates the MCP server's `get_info()` instructions to:

- Link Macro items with **plain Markdown URLs** of the form `{base_url}/app/<type>/<id>` (matching the frontend's `buildSimpleEntityUrl` / DocumentCard URL format), where `<type>` is the item type (`md`, `channel`, `chat`, `project`, `task`, `email`).
- Explicitly **forbid** emitting `<m-document-mention>` tags (or any Macro internal mention markup) in MCP tool responses / chat text. The mention format is reserved for the body of documents the AI *creates* via `CreateDocument`.
- Render lists of Macro items as a **Markdown table** with columns `number`, `name`, `link`.

The `base_url` comes from the existing env-var mechanism: `macro_service_urls::AppServiceUrl` (overridable via `OVERRIDE_APP_SERVICE_URL`, with per-environment defaults — `https://macro.com` in prod). It is resolved in `main.rs` and threaded into `AuthenticatedToolService`.

## How it was found

_not recorded_

## Prevention

- Added a unit test asserting the MCP instructions build item links from the app base URL, forbid mention tags, and describe the `number`/`name`/`link` table columns.
- `cargo build -p mcp_service` and `cargo test -p mcp_service tool_service` pass (7/7).

Closes macro-1917.

## Prior art

_not recorded_
