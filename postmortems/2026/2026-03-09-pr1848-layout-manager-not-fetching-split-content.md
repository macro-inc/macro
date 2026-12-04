---
pr: 1848
title: "fix(splits): layout manager not fetching split content"
date: 2026-03-09
area: "splits"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix(splits): layout manager not fetching split content

[#1848](https://github.com/macro-inc/macro/pull/1848), merged 2026-03-09.

## Symptom

Split content could fail to update when the split state changed.

## Root cause

The `content` accessor in `layoutManager.ts` closed over `currentSplit` instead of reading the reactive split accessor.

## Fix

`createSplitLayout` reads `s()!.content` whenever the accessor is evaluated. It now follows the current split content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
