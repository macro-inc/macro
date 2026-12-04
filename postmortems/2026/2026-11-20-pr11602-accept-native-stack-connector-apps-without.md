---
pr: 11602
title: "fix(agents): accept native-stack connector apps without Pipedream"
date: 2026-11-20
area: "agents"
crates:
  - "ai_tools"
  - "bots"
  - "document_storage_service"
paths:
  - "crates/ai_tools/src/mcp_app_catalog.rs"
  - "crates/ai_tools/src/mcp_app_catalog/test.rs"
  - "crates/ai_tools/src/tool_context.rs"
  - "crates/bots/src/domain/ports.rs"
  - "crates/bots/src/domain/service.rs"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(agents): accept native-stack connector apps without Pipedream

[#11602](https://github.com/macro-inc/macro/pull/11602), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a1f989-4575-7650-97e5-6c761ec0459e

## Fix

The agent MCP app check now accepts a slug listed in `mcp_overlays` (apps served by the native MCP stack, such as `github`) without asking Pipedream, and only asks Pipedream's directory for the rest. Document storage (Settings → Agents) and the ConfigureAgent tool both build the catalog with the overlay table.

## How it was found

_not recorded_

## Prevention

Added `ai_tools` unit tests: an overlaid slug is accepted with no Pipedream client, a non-overlay slug is still refused, and an unreadable overlay table refuses rather than storing the slug unverified.

## Prior art

_not recorded_
