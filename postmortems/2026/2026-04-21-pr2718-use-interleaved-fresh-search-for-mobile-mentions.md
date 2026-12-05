---
pr: 2718
title: "fix(mentions): use interleaved fresh search for mobile mentions"
date: 2026-04-21
area: "mentions"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
severity: user-facing
source: enriched
---

# fix(mentions): use interleaved fresh search for mobile mentions

[#2718](https://github.com/macro-inc/macro/pull/2718), merged 2026-04-21.

## Symptom

Mobile mention suggestions appeared in category blocks.

## Root cause

`MentionsMenuInner` concatenated results from each mention source without a shared ranking step.

## Fix

`MentionsMenu.tsx` passes the combined results and search term to `mobileAllSearch`. Fuzzy match and freshness now rank the suggestions across categories.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
