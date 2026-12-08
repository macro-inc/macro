---
pr: 9171
title: "fix(agents): keep the new chat composer height steady across modes"
date: 2026-10-30
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentPicker.tsx"
severity: user-facing
source: enriched
---

# fix(agents): keep the new chat composer height steady across modes

[#9171](https://github.com/macro-inc/macro/pull/9171), merged 2026-10-30.

## Symptom

Switching the new chat composer from Auto to Chat or Code shifted its height by nearly two pixels.

## Root cause

The desktop `AgentPicker` trigger was 33.75 pixels tall while other row controls were 32 pixels.

## Fix

`AgentPicker.tsx` uses `h-8` for the trigger. Showing it now preserves the row and composer height.

## How it was found

Rendered measurements showed the height changing between Auto and Chat.

## Prevention

No new regression test added.

## Prior art

None found.
