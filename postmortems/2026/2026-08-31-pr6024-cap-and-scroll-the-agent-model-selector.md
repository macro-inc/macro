---
pr: 6024
title: "fix(block-agent): cap and scroll the agent model selector"
date: 2026-08-31
area: "block-agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/ui/AgentModelSelector.tsx"
severity: user-facing
source: backfilled
---

# fix(block-agent): cap and scroll the agent model selector

[#6024](https://github.com/macro-inc/macro/pull/6024), merged 2026-08-31.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Caps the agent session model list at 10 rows (or the room the popper has) and scrolls the rest, with the next row half-shown under a gradient so the overflow is visible.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
