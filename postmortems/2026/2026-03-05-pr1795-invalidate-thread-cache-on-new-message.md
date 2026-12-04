---
pr: 1795
title: "fix(email): Invalidate thread cache on new message"
date: 2026-03-05
area: "email"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: backfilled
---

# fix(email): Invalidate thread cache on new message

[#1795](https://github.com/macro-inc/macro/pull/1795), merged 2026-03-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Invalidate thread cache when a new message comes in for a thread, so the thread is re-fetched the next time it's loaded instead of showing the stale cached thread that doesn't have the new message

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
