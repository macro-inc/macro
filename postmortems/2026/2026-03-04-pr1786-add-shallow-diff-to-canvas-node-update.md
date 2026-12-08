---
pr: 1786
title: "fix(canvas): add shallow diff to canvas node update"
date: 2026-03-04
area: "canvas"
crates: []
paths:
  - "js/app/packages/block-canvas/store/canvasData.ts"
severity: user-facing
source: enriched
---

# fix(canvas): add shallow diff to canvas node update

[#1786](https://github.com/macro-inc/macro/pull/1786), merged 2026-03-04.

## Symptom

Canvas nodes could be marked for update as soon as a canvas mounted, even when their data was unchanged.

## Root cause

The updater in `canvasData.ts` unconditionally merged the incoming fields and set the pending flag after locating a node.

## Fix

Compare the provided fields against the current node in `useUpdateNode`. Update the store, mark it pending, and run optional autosave only when a field differs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1632](https://github.com/macro-inc/macro/pull/1632): Earlier attempt to prevent canvas saves during initialization.
