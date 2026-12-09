---
pr: 3477
title: "fix: move screencast top right"
date: 2026-05-21
area: "repo"
crates: []
paths:
  - "js/app/packages/ui/components/ScreencastHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix: move screencast top right

[#3477](https://github.com/macro-inc/macro/pull/3477), merged 2026-05-21.

## Symptom

The screencast keyboard overlay appeared at the bottom right and stacked new entries below existing ones.

## Root cause

`ScreencastHotkeys.tsx` used `bottom-3` and a standard flex column.

## Fix

The overlay uses `top-3` and `flex-col-reverse`. New keystrokes now appear at the top right with older entries below.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#3433](https://github.com/macro-inc/macro/pull/3433): Moved the same screencast overlay to the right edge.
