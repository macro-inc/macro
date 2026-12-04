---
pr: 8552
title: "fix(block-md): tab from the document title into the body"
date: 2026-10-22
area: "block-md"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/Notebook.tsx"
  - "apps/web/src/features/block-md/component/TitleEditor.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(block-md): tab from the document title into the body

[#8552](https://github.com/macro-inc/macro/pull/8552), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Pressing Tab while typing a document's title should move to the body.
Instead the title lost focus, and the next Tab switched the Drive tab
(My Files → Recent), which closed the document.

Hotkey logging showed why. A document has no hotkey scope of its own;
`BlockContainer` and the notebook register on the split scope, which
they share with the hosting view. Drive binds `tab` / `shift+tab` there
to "Next tab" / "Previous tab" (`useViewTabHotkeys`, not run while an
input is focused).

1. Tab in the title: "Next tab" is skipped because an editable element
   has focus, nothing else claims the key, and the browser moves focus
   to the "Add tags" button under the title.
2. Tab again: focus is on a button, so "Next tab" runs and Drive leaves
   the document.

## Fix

```
before                                after
title ─Tab─▶ browser default          title ─Tab─▶ TitleEditor KEY_TAB_COMMAND
             focus "Add tags"                      caret at body start
      ─Tab─▶ split scope: Drive       button ─Tab─▶ split scope: notebook
             "Next tab" → closes doc                override eclipses "Next tab",
                                                    returns false → native focus
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
