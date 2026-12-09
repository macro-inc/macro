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
source: enriched
---

# fix(block-agent): cap and scroll the agent model selector

[#6024](https://github.com/macro-inc/macro/pull/6024), merged 2026-08-31.

## Symptom

An agent model dropdown could grow past its available space when the harness advertised many models.

## Root cause

The option group in `AgentModelSelector.tsx` lacked a scrollable height cap.

## Fix

Cap the list at ten complete rows plus part of the next row, clamped to the popper's available height. Add scrolling and a gradient to indicate more options.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
