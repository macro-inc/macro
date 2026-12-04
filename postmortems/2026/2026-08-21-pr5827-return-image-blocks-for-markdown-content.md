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
source: backfilled
---

# fix(mcp): return image blocks for markdown content

[#5827](https://github.com/macro-inc/macro/pull/5827), merged 2026-08-21.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

[fix(mcp): return image blocks for markdown content from mcp](https://macro.com/app/task/01a024f7-0f20-73ff-92c7-ef03a87b907f)

`ReadContent` already emits `{ type: "staticImage", url }` / `{ type: "dssImage", id }`. In-app chat fetches those; MCP was wrapping the JSON in `CallToolResult::structured` only, so clients never got `type: "image"` blocks.

This expands images at the MCP boundary (frozen `ai_toolset` / in-app JSON stays as-is). Failed fetches are skipped.

CodeRabbit follow-up:
- Cap at 8 images and 8 MiB per body (streamed; honor `Content-Length`).
- User-supplied `staticImage` URLs go through a no-redirect client and are rejected unless they resolve to a public http(s) address. DSS/presigned fetches stay on the internal path.


<div><a href="https://cursor.com/agents/bc-a233042f-a923-47af-8036-23c3a37417d4?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-a233042f-a923-47af-8036-23c3a37417d4&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
