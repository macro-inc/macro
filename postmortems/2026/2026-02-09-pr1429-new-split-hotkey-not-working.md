---
pr: 1429
title: "fix(hotkey): new split hotkey not working"
date: 2026-02-09
area: "hotkey"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix(hotkey): new split hotkey not working

[#1429](https://github.com/macro-inc/macro/pull/1429), merged 2026-02-09.

## Symptom

The new-split keyboard shortcuts could fail to open another entity list when one was already open.

## Root cause

`GlobalShortcuts` used `insertSplit`, which delegates to `openWithSplit` with duplicate views disallowed by default.

## Fix

`GlobalHotkeys.tsx` calls `openWithSplit` with `allowDuplicate: true` for both shortcuts. The capacity guard now uses `canAppendSplit`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
