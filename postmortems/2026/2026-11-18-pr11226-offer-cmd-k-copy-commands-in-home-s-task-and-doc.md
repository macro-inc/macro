---
pr: 11226
title: "fix(home): offer Cmd+K copy commands in Home's task and doc previews"
date: 2026-11-18
area: "home"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "docs/agent-guide/home.md"
severity: user-facing
source: enriched
---

# fix(home): offer Cmd+K copy commands in Home's task and doc previews

[#11226](https://github.com/macro-inc/macro/pull/11226), merged 2026-11-18.

## Symptom

When focus was in a Home task or Markdown preview, Command K did not offer that item's copy commands.

## Root cause

The preview registered no entity commands, and the surrounding Home list already owned the same command tokens on the split scope.

## Fix

Register the detail actions with `useBlockEntityCommands` in `HomeEntityDetailRouteView.tsx`. Give the preview its own nested hotkey scope so focusing it selects the item's actions.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
