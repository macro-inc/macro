---
pr: 3001
title: "fix(command-menu): hide open-in-new-split hint when split can't be appended"
date: 2026-05-01
area: "command-menu"
crates: []
paths:
  - "js/app/packages/app/component/command/CommandMenu.tsx"
severity: user-facing
source: enriched
---

# fix(command-menu): hide open-in-new-split hint when split can't be appended

[#3001](https://github.com/macro-inc/macro/pull/3001), merged 2026-05-01.

## Symptom

The command palette offered a new-split shortcut even when the current layout could not append a split.

## Root cause

`CommandMenuFooter` rendered both Shift+Enter hints without checking the split manager.

## Fix

`CommandMenuInner` passes the result of `canAppendSplit()` to the footer. The footer hides both new-split hints when that result is false.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
