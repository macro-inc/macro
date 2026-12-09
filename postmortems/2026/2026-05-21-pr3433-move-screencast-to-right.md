---
pr: 3433
title: "fix: move screencast to right"
date: 2026-05-21
area: "repo"
crates: []
paths:
  - "js/app/packages/ui/components/ScreencastHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix: move screencast to right

[#3433](https://github.com/macro-inc/macro/pull/3433), merged 2026-05-21.

## Symptom

_not recorded_

## Root cause

`ScreencastHotkeys` anchored its overlay to the bottom-left corner.

## Fix

`ScreencastHotkeys.tsx` uses `right-3` for the fixed overlay. The overlay now appears at the bottom-right.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
