---
pr: 2640
title: "fix[split]: accessing undefined split content"
date: 2026-04-16
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix[split]: accessing undefined split content

[#2640](https://github.com/macro-inc/macro/pull/2640), merged 2026-04-16.

## Symptom

Closing a split could cause reactive consumers to read its content after it had been removed.

## Root cause

The content accessor in `createSplitLayout` in `layoutManager.ts` assumed the split was still in `state.splits`. Reactive reads could outlast that entry.

## Fix

The accessor uses optional access to read the split's current content. It remembers the most recent defined value and returns it to consumers that read after the split is removed.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
