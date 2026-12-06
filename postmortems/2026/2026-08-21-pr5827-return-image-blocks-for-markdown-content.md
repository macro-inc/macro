---
pr: 5827
title: "fix(mcp): return image blocks for markdown content"
date: 2026-08-21
area: "mcp"
crates:
  - "mcp_service"
paths:
  - "Cargo.lock"
  - "services/mcp_service/Cargo.toml"
  - "services/mcp_service/src/main.rs"
  - "services/mcp_service/src/markdown_images.rs"
  - "services/mcp_service/src/markdown_images/test.rs"
  - "services/mcp_service/src/tool_service.rs"
severity: user-facing
source: enriched
---

# fix(mcp): return image blocks for markdown content

[#5827](https://github.com/macro-inc/macro/pull/5827), merged 2026-08-21.

## Symptom

MCP clients reading Markdown did not get renderable image blocks.

## Root cause

`ReadContent` produced image references, but the MCP adapter returned only structured JSON.

## Fix

Resolve static and stored image references in `mcp_service/src/markdown_images.rs` and attach image blocks at the MCP boundary. Skip failed fetches and cap expansion by image count and bytes, with public-origin checks for external fetches.

## How it was found

_not recorded_

## Prevention

`services/mcp_service/src/markdown_images/test.rs` checks collection of static and stored image references and excludes plain text and unrelated JSON.

## Prior art

None found.
