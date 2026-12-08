---
pr: 4925
title: "fix(splits): blanking on split events"
date: 2026-07-16
area: "splits"
crates:
  - "web"
paths:
  - "apps/web/src/features/next-soup/soup-view/soup-view-context.tsx"
severity: user-facing
source: enriched
---

# fix(splits): blanking on split events

[#4925](https://github.com/macro-inc/macro/pull/4925), merged 2026-07-16.

## Symptom

The list view could blank when split events occurred.

## Root cause

In `soup-view-context.tsx`, `activeListView` was an un-memoized accessor over split state.

## Fix

Wrap the existing list-view lookup in `createMemo`. Downstream consumers now react when the resolved view changes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
