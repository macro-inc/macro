---
pr: 12084
title: "fix(time-tracking): match the task's Time chip to the chips beside it"
date: 2026-11-25
area: "time-tracking"
crates:
  - "web"
paths:
  - "apps/web/src/features/time-tracking/components/time-pill.tsx"
  - "docs/agent-guide/tasks.md"
severity: user-facing
source: enriched
---

# fix(time-tracking): match the task's Time chip to the chips beside it

[#12084](https://github.com/macro-inc/macro/pull/12084), merged 2026-11-25.

## Symptom

The Time chip in a task read darker and had a larger icon than adjacent properties.

## Root cause

`time-pill.tsx` used the outline variant and a fixed 14-pixel clock.

## Fix

The Time chip uses the secondary variant and the same responsive icon sizes as neighboring properties. The task agent guide describes the appearance.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
