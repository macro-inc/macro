---
pr: 4371
title: "fix(split-layout): keep history items reactive so entry-state capture isn't skipped"
date: 2026-06-29
area: "split-layout"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/history.ts"
severity: user-facing
source: enriched
---

# fix(split-layout): keep history items reactive so entry-state capture isn't skipped

[#4371](https://github.com/macro-inc/macro/pull/4371), merged 2026-06-29.

## Symptom

Going back in split history could restore an empty search or lose other saved entry state after several navigations.

## Root cause

In `split-layout/history.ts`, `createHistory` mutated its items array in place while the index was reactive. A store reader could see a live index against stale length, causing `captureCurrentEntryState` to exit early.

## Fix

History items now live in a signal with immutable updates. The implementation batches related item and index writes so readers can capture the current entry state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#4353](https://github.com/macro-inc/macro/pull/4353): Addressed split navigation synchronization using the same history state.
