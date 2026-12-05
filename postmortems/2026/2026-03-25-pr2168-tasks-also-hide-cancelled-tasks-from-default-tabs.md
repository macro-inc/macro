---
pr: 2168
title: "fix[tasks]: also hide cancelled tasks from default tabs"
date: 2026-03-25
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/soup-filter-presets.ts"
  - "js/app/packages/app/component/next-soup/filters/configs.ts"
severity: user-facing
source: enriched
---

# fix[tasks]: also hide cancelled tasks from default tabs

[#2168](https://github.com/macro-inc/macro/pull/2168), merged 2026-03-25.

## Symptom

Canceled tasks appeared in the default task tabs.

## Root cause

In `next-soup/filters/configs.ts`, `task-not-completed` excluded completed tasks and allowed canceled ones.

## Fix

Define `active-task` to exclude completed and canceled tasks. Use it for the default task tab presets in `app-sidebar/soup-filter-presets.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
