---
pr: 9163
title: "fix(mcp): hide LinkedIn from the connector catalog"
date: 2026-10-30
area: "mcp"
crates:
  - "pipedream_mcp"
  - "src"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-cognition/generated/tools/types.ts"
  - "crates/pipedream_mcp/AGENTS.md"
  - "crates/pipedream_mcp/src/domain/ports.rs"
  - "crates/pipedream_mcp/src/domain/service/discovery.rs"
  - "crates/pipedream_mcp/src/outbound/api.rs"
  - "crates/pipedream_mcp/src/outbound/api/test.rs"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: backfilled
---

# fix(mcp): hide LinkedIn from the connector catalog

[#9163](https://github.com/macro-inc/macro/pull/9163), merged 2026-10-30.

## Symptom

_not recorded_

## Root cause

LinkedIn's Pipedream tools can only post and look up profiles by ID; they
can't search people or read a feed, which is what users connect it expecting.
Stop offering it.

Task: https://macro.com/app/task/01a189cc-c79d-7984-b825-f1bdfa115bec

## Fix

- `outbound/api.rs`: `HIDDEN_APP_SLUGS` (`linkedin`), checked in one
  `offered_catalog_entry` filter shared by `search` and `retrieve`. That covers
  catalog browsing, agent connector discovery, and agent MCP pinning, which
  call `retrieve` directly, so a filter in the domain `browse_catalog` would
  miss them. Also removes the duplicated entry mapping in `search`.
- Existing LinkedIn connections are untouched and can still be disconnected.
- Discovery's schema example no longer names LinkedIn; docs updated.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
