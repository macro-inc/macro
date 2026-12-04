---
pr: 2808
title: "fix(ci): correct code path for mcp service"
date: 2026-04-23
area: "ci"
crates: []
paths:
  - ".github/services-config.json"
severity: ci
source: enriched
---

# fix(ci): correct code path for mcp service

[#2808](https://github.com/macro-inc/macro/pull/2808), merged 2026-04-23.

## Symptom

CI's MCP service change detection used stale paths.

## Root cause

The MCP entry in `.github/services-config.json` still tracked the old cognition-service binary and OAuth module paths.

## Fix

Replace the obsolete paths with the `mcp_service` and `ai_tools` directory patterns. CI can then detect edits in the service and its tools.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
