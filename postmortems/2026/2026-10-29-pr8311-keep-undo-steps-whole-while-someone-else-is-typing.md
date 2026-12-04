---
pr: 8311
title: "fix(collab): keep undo steps whole while someone else is typing"
date: 2026-10-29
area: "collab"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/undo.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: backfilled
---

# fix(collab): keep undo steps whole while someone else is typing

[#8311](https://github.com/macro-inc/macro/pull/8311), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

While someone else is typing in the document, one **Ctrl+Z** takes back only the last character or two you typed, not the whole burst. A collaborator's activity breaks your undo history into per-keystroke steps. The history keeps 100 steps, so in a busy document "undo everything I just did" runs out early.

**Reproduce** (two people on one markdown document):

1. Bob types continuously anywhere in the document.
2. Meanwhile Alice types `hello world` at a normal speed.
3. Alice presses Ctrl+Z once.

Expected: `hello world` is gone, as it is when Alice is alone. Got: **`hello wor`**, `hello w`, or similar; the result depends on when Bob's edits arrived. `regressions.browser.e2e.ts` fails without this change:

```
- "text": "Peer A:"
+ "text": "Peer A:hello w"
```

## Fix

`registerLoroHistory` (`collaboration/undo.ts`) decides from each Lexical update whether to merge it into the current undo group or start a new one. Remote changes go through it too:

```
Alice: h e l l o   w  o  r  l  d
Bob:          ▲      ▲     ▲          remote change applied (collaboration tag)
              └ CollabProvider then restores Alice's caret: a selection-only update
                that set prevChangeType = OTHER, so Alice's next character was
                not "the same kind of change" and opened a new undo group
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts`

## Prior art

_not recorded_
