---
pr: 8310
title: "fix(collab): keep the caret after a line break when a remote edit lands"
date: 2026-10-29
area: "collab"
crates:
  - "lexical-core"
  - "web"
paths:
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/CollabProvider.tsx"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/cursor.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/undo.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/README.md"
  - "apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts"
  - "packages/lexical-core/constants.ts"
severity: user-facing
source: backfilled
---

# fix(collab): keep the caret after a line break when a remote edit lands

[#8310](https://github.com/macro-inc/macro/pull/8310), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

If your caret sits right after a line break, any edit by someone else, anywhere in the document, moves it to the start of the block. Your next keystrokes land there.

**Reproduce** (two people on one markdown document):

1. Alice types `abc` and presses **Shift+Enter**. Her caret is now on the new empty line.
2. Bob types anything, anywhere in the document.
3. Alice types `xyz`.

Expected `abc⏎xyz`; Alice gets **`xyzabc⏎`**. The same happens on a new line in a code block (```` ``` ```` Enter, `abc`, Enter, then a remote edit, then `xyz`: the block holds `xyzabc⏎`). It hits only the person whose caret is after the line break, never anyone alone in the document. The fuzzer found it in nearly every 3-person seed, and `regressions.browser.e2e.ts` fails without this change:

```
- "text": "Peer A:abc\nxyz"
+ "text": "xyzPeer A:abc\n"
```

## Fix

After applying a remote change, `CollabProvider` puts the local caret back from its Loro cursor (`$createSelectionFromPeerAwareness`). A caret after a line break is a Lexical *element* point: element node, child offset. Element points were lost both ways:

```
             encode (lexicalPointToCursor)            decode ($createPointFromKeyAndOffset)
before:  (paragraph, 2) → cursor on the paragraph's   → offset forced to 0 for element points
                          place in its parent list       → (paragraph, 0): start of the block
after:   (paragraph, 2) → cursor in the paragraph's   → that child offset, clamped
                          own children list             → (paragraph, 2)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/component/LexicalMarkdown/fuzz/regressions.browser.e2e.ts`

## Prior art

_not recorded_
