---
pr: 2318
title: "fix: command k viewed at outside recently viewed limit"
date: 2026-03-31
area: "repo"
crates: []
paths:
  - "js/app/packages/core/internal/trackBlockOpened.ts"
  - "js/app/packages/queries/soup/recently-viewed.ts"
severity: user-facing
source: enriched
---

# fix: command k viewed at outside recently viewed limit

[#2318](https://github.com/macro-inc/macro/pull/2318), merged 2026-03-31.

## Symptom

Opening an item outside the recent list limit could leave it absent from Command-K's recently viewed results.

## Root cause

The block-open tracking code updated view state without inserting a missing item into the cached recently viewed page.

## Fix

Add `ensureItemInRecentlyViewed` in `queries/soup/recently-viewed.ts` to prepend a cached entity if absent while preserving the limit. Call it from `core/internal/trackBlockOpened.ts`, after fetching the entity when required.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1306](https://github.com/macro-inc/macro/pull/1306): Earlier change to record shared documents in view history when opened.
