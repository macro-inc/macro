---
pr: 1886
title: "fix: not able to create duplicate block splits with hotkey"
date: 2026-03-11
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/split-layout/layoutManager.ts"
severity: user-facing
source: enriched
---

# fix: not able to create duplicate block splits with hotkey

[#1886](https://github.com/macro-inc/macro/pull/1886), merged 2026-03-11.

## Symptom

Callers could not explicitly open a duplicate block in a new split.

## Root cause

`createSplitLayout` in `js/app/packages/app/component/split-layout/layoutManager.ts` always ran the duplicate check for new splits.

## Fix

`CreateNewSplitOptions` adds `allowDuplicate`, and the layout code forwards it to split creation. The duplicate check is skipped for callers that opt in.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
