---
pr: 2616
title: "fix: remove close split by escape key"
date: 2026-04-16
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/use-soup-view-hotkeys.ts"
severity: user-facing
source: enriched
---

# fix: remove close split by escape key

[#2616](https://github.com/macro-inc/macro/pull/2616), merged 2026-04-16.

## Symptom

Pressing Escape in Soup could close the split or navigate it back.

## Root cause

`useSoupViewHotkeys` called `splitHandle.close()` and `splitHandle.goBack()` under separate Escape conditions.

## Fix

Remove both branches from the Escape handler in `use-soup-view-hotkeys.ts`. Those conditions no longer trigger split navigation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
