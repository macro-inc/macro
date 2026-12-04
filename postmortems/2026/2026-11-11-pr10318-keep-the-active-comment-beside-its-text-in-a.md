---
pr: 10318
title: "fix(comments): keep the active comment beside its text in a crowded margin"
date: 2026-11-11
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/commentLayout.test.tsx"
  - "apps/web/src/features/block-md/comments/commentLayout.ts"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): keep the active comment beside its text in a crowded margin

[#10318](https://github.com/macro-inc/macro/pull/10318), merged 2026-11-11.

## Symptom

_not recorded_

## Root cause

In a Markdown document with many comments close together, margin cards stop lining up with the text they belong to, and selecting a comment does not bring its card back beside its highlight. Task: MACRO-5188.

Two causes in `stackMarginThreads` and the layout effect around it:

- Since #8459, a final "floor" pass pushed the whole stack down whenever the cards above the selected one did not fit between the top of the page and its text. The selected card moved down with them, so in a crowded margin it never sat beside its text. With twelve comments on consecutive lines, selecting the last one left its card 867px below its highlight.
- The layout read the active mark with `untrack`, so selecting a thread only re-anchored the stack if some card also changed height. Opening a thread as a viewer who cannot reply, where no reply composer appears, moved nothing.

## Fix

The selected card stays beside its highlight, clamped only so it ends inside the page and never starts above its top. Cards below are pushed down; cards above are pushed up and may pass the top of the page instead of moving the selected card off its text, as in Google Docs. With nothing selected the stack still starts at the first comment, so every card is reachable by deselecting or by selecting its text.

```
before (Line 12 selected)          after (Line 12 selected)
Line 11 text   | card 5            Line 11 text   | card 11
Line 12 text   | card 6            Line 12 text   | card 12  <- selected
...            | ...               ...            |
               | card 12  (+867px)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/comments/commentLayout.test.tsx`

## Prior art

_not recorded_
