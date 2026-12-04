---
pr: 3890
title: "fix: unwrap none loro race condition"
date: 2026-06-15
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/collaboration/undo.ts"
severity: user-facing
source: enriched
---

# fix: unwrap none loro race condition

[#3890](https://github.com/macro-inc/macro/pull/3890), merged 2026-06-15.

## Symptom

Starting a collaborative Markdown undo group could throw an unwrap error.

## Root cause

`registerLoroHistory` in `undo.ts` called `undoManager.groupStart()` directly at both grouping sites and let exceptions propagate.

## Fix

A new `tryGroupStart` wrapper catches and logs exceptions from the undo manager. Both grouping sites use it.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
