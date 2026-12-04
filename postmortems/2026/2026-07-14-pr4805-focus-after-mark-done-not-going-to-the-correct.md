---
pr: 4805
title: "fix(soup): focus after mark done not going to the correct item"
date: 2026-07-14
area: "soup"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/create-soup-state.ts"
severity: user-facing
source: enriched
---

# fix(soup): focus after mark done not going to the correct item

[#4805](https://github.com/macro-inc/macro/pull/4805), merged 2026-07-14.

## Symptom

Focus could move to the wrong row after marking a Soup item done.

## Root cause

`make-mark-done-action.ts` chose an adjacent index directly, without skipping structural rows or other items being marked done.

## Fix

The action searches for the next eligible row, skipping marked entities, group headers, and load-more rows. `create-soup-state.ts` exposes navigation options for those searches.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
