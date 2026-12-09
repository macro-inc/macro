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
source: enriched
---

# fix(mcp): emit URLs not mention tags in MCP responses (macro-1917)

[#4191](https://github.com/macro-inc/macro/pull/4191), merged 2026-06-18.

## Symptom

MCP clients displayed internal document mention tags as raw text.

## Root cause

The MCP server's `get_info()` instructions steered responses toward markup that only the app renderer understands.

## Fix

The instructions tell the model to link entities using plain Markdown URLs and avoid internal mention markup. `mcp_service/src/main.rs` reads the configured app base URL for those links.

## How it was found

_not recorded_

## Prevention

`rust/cloud-storage/mcp_service/src/tool_service/test.rs` adds `server_instructions_link_items_as_urls_not_mention_tags`.

## Prior art

None found.
