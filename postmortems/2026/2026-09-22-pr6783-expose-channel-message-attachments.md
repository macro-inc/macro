---
pr: 6783
title: "fix(mcp): expose channel message attachments"
date: 2026-09-22
area: "mcp"
crates:
  - "mcp_service"
paths:
  - "Cargo.lock"
  - "docs/AGENT_GUIDE/channels.md"
  - "services/mcp_service/Cargo.toml"
  - "services/mcp_service/src/main.rs"
  - "services/mcp_service/src/markdown_images.rs"
  - "services/mcp_service/src/markdown_images/test.rs"
  - "services/mcp_service/src/tool_response.rs"
  - "services/mcp_service/src/tool_response/test.rs"
  - "services/mcp_service/src/tool_service.rs"
  - "services/mcp_service/src/tool_service/test.rs"
severity: user-facing
source: enriched
---

# fix(mcp): expose channel message attachments

[#6783](https://github.com/macro-inc/macro/pull/6783), merged 2026-09-22.

## Symptom

MCP reads of channels, replies, or context previews did not expose image and video attachments in the tool response.

## Root cause

_not recorded_

## Fix

Add response enrichment in `services/mcp_service/src/tool_response.rs` to retain download URLs and expand distinct images inline within the fetch limit. Keep video attachments available by URL.

## How it was found

_not recorded_

## Prevention

Add regression coverage in `services/mcp_service/src/tool_response/test.rs` and update the Markdown image and tool service test modules.

## Prior art

- [#5827](https://github.com/macro-inc/macro/pull/5827): It added inline image blocks for Markdown reads at the same MCP boundary.
