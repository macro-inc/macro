---
pr: 10343
title: "fix(mentions): pick the mention on Enter at once instead of deferring it"
date: 2026-11-12
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/CommandMenu.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/util/debounce.ts"
  - "apps/web/src/lib/core/util/run-when-current.test.ts"
  - "apps/web/src/lib/core/util/run-when-current.ts"
severity: user-facing
source: backfilled
---

# fix(mentions): pick the mention on Enter at once instead of deferring it

[#10343](https://github.com/macro-inc/macro/pull/10343), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Enter pressed within the menus' 60 ms query debounce was queued until the list caught up with the typed text. If the person kept typing, the term changed first, the mentions menu closed, and the queued pick was dropped: the mention stayed literal text and the message went out without it. The functional test for mentioning a group participant in an external chat composer fails on main for this reason.

## Fix

- Add `flushableDebouncedDependent`: a debounced view of a signal that can be brought up to date at once.
- Enter in the mentions menu, and Enter and Shift+Enter in the command menu, flush the query to the typed text and act immediately. The action is still for the text on screen, and nothing is deferred.
- Remove `createRunWhenCurrent`.
- A component test presses Enter within the debounce and keeps typing: the typed text's row is picked once and is not lost.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/util/run-when-current.test.ts`

## Prior art

_not recorded_
