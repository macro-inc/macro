---
pr: 1632
title: "fix(canvas): no save on init"
date: 2026-02-23
area: "canvas"
crates: []
paths:
  - "js/app/packages/block-canvas/store/canvasData.ts"
severity: user-facing
source: enriched
---

# fix(canvas): no save on init

[#1632](https://github.com/macro-inc/macro/pull/1632), merged 2026-02-23.

## Symptom

Opening a canvas marked it for saving before the user made an edit.

## Root cause

The bulk node, edge, and group setters in `canvasData.ts` always set `pendingUpdates`, including when loading the initial graph.

## Fix

`useLoadCanvasData` passes an initialization option for all three collections. Their setters skip the pending-update flag during initialization.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
