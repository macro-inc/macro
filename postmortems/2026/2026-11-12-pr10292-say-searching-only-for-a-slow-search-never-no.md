---
pr: 10292
title: "fix(mentions): say \"Searching\u2026\" only for a slow search, never \"No results\" before sources answer"
date: 2026-11-12
area: "mentions"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.tsx"
  - "apps/web/src/lib/core/util/steady-flag.test.ts"
  - "apps/web/src/lib/core/util/steady-flag.ts"
severity: user-facing
source: backfilled
---

# fix(mentions): say "Searching…" only for a slow search, never "No results" before sources answer

[#10292](https://github.com/macro-inc/macro/pull/10292), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

The mentions menu showed "No results" whenever its list was empty, including while the typed term was still debounced and while the people, contact, and email sources were loading. The message appeared before the search had finished.

Showing a searching label for every such moment would flash instead: sources usually answer within tens of milliseconds of a keystroke.

## Fix

- Add `createSteadyFlag`: a flag that turns on only after its source has stayed on for 300 ms and then stays on for at least 500 ms.
- The empty state shows the searching label through it, so it appears only for a search that is really taking a while and never for a few frames. While sources are loading and the label is not yet due, the label already shown for this run of empty lists stays; a run starts blank, and ends when rows are listed or the menu closes.
- "No results" appears once the list matches the typed term and the sources have answered.
- Both labels use the existing translated messages.
- Unit tests cover the flag (bursts shorter than the delay, the hold time, gaps between keystrokes); a component test covers the quick answer, the slow search, and the hold.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/MentionsMenu.test.tsx`
- `apps/web/src/lib/core/util/steady-flag.test.ts`

## Prior art

_not recorded_
