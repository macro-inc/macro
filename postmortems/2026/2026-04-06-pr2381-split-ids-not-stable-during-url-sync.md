---
pr: 2381
title: "fix(splits): split ids not stable during url sync"
date: 2026-04-06
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix(splits): split ids not stable during url sync

[#2381](https://github.com/macro-inc/macro/pull/2381), merged 2026-04-06.

## Symptom

Navigating via URL sync could remount split panels and disrupt their resize state even when the layout stayed the same.

## Root cause

`reconcileSplits` in `layoutManager.ts` keyed existing splits by content, so changed content could produce a new split ID.

## Fix

`reconcileSplits` reuses split state when reconciling content changes in an existing layout. This preserves split IDs and lets panels keep their mounted state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
