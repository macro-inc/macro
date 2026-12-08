---
pr: 3308
title: "fix: flag slack mcp"
date: 2026-05-15
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/AI/constant/mcpServers.ts"
severity: user-facing
source: enriched
---

# fix: flag slack mcp

[#3308](https://github.com/macro-inc/macro/pull/3308), merged 2026-05-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`mcpServers.ts` comments out the messaging integration entry in `QUICK_CONNECT_SERVERS`. This removes its preset from the AI quick-connect list.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
