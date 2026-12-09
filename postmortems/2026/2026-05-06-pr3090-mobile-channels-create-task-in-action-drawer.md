---
pr: 3090
title: "fix[mobile channels]: create task in action drawer"
date: 2026-05-06
area: "unknown"
crates: []
paths:
  - "js/app/packages/channel/Mobile/ActionDrawer.tsx"
severity: user-facing
source: enriched
---

# fix[mobile channels]: create task in action drawer

[#3090](https://github.com/macro-inc/macro/pull/3090), merged 2026-05-06.

## Symptom

The mobile channel message action drawer did not offer Create task.

## Root cause

`buildActionItems` in `js/app/packages/channel/Mobile/ActionDrawer.tsx` did not map the available `onCreateTask` handler into a drawer item.

## Fix

The drawer adds a `create-task` action ID, a Create task menu item, and a check-square icon. The item uses `actions?.onCreateTask`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
