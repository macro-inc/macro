---
pr: 4371
title: "fix(split-layout): keep history items reactive so entry-state capture isn't skipped"
date: 2026-06-29
area: "split-layout"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/history.ts"
severity: user-facing
source: backfilled
---

# fix(split-layout): keep history items reactive so entry-state capture isn't skipped

[#4371](https://github.com/macro-inc/macro/pull/4371), merged 2026-06-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`createHistory` kept `index` in a signal but `items` as an in-place-mutated array. Since `SplitState.history` lives in the splits store, in-place mutations were invisible to store readers — `split.history.items.length` read stale (stuck at the seed length) while the `index` signal tracked live, so after enough navigations `index` exceeded the stale length and `captureCurrentEntryState`'s `idx >= items.length` guard started bailing, dropping per-entry state (e.g. search text) so it restored empty on back navigation. Store `items` in a signal with immutable updates so `index` and `items` stay consistent for store readers.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
