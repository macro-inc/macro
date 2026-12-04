---
pr: 12127
title: "fix(markdown): stop images flashing when collaborators edit"
date: 2026-11-25
area: "markdown"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/reconcile.ts"
severity: user-facing
source: enriched
---

# fix(markdown): stop images flashing when collaborators edit

[#12127](https://github.com/macro-inc/macro/pull/12127), merged 2026-11-25.

## Symptom

Images without explicit resize dimensions flashed to a loading state when another client edited a collaborative document.

## Root cause

`$reconcileLexicalState` treated Loro's `null` and Lexical's `undefined` as different values for unset media dimensions, causing needless node updates and decorator remounts.

## Fix

`collaboration/reconcile.ts` uses `isSameNodeValue` to consider equivalent unset state equal. Real value changes still reach `updateFromJSON`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
