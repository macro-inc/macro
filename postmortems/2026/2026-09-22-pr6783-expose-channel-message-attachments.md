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
source: backfilled
---

# fix(mcp): expose channel message attachments

[#6783](https://github.com/macro-inc/macro/pull/6783), merged 2026-09-22.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Return inline images and image/video download URLs from MCP channel reads, including replies and previews. Deduplicate images and bound fetches; videos remain available to video-capable tools.

Validation: `just check`, service type-checking, and 8 isolated regression tests passed. Full service tests are blocked by a local Postgres missing-file error.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
