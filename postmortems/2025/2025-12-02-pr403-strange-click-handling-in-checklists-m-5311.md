---
pr: 403
title: "fix(md): strange click handling in checklists [M-5311]"
date: 2025-12-02
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: enriched
---

# fix(md): strange click handling in checklists [M-5311]

[#403](https://github.com/macro-inc/macro/pull/403), merged 2025-12-02.

## Symptom

Pointer clicks on markdown checklists could restore the editor's old selection as the
editor gained focus.

## Root cause

`MarkdownEditor` used the same root `focusin` handler for pointer and programmatic
focus, calling the editor's selection-preserving focus path in both cases.

## Fix

`js/app/packages/block-md/component/MarkdownEditor.tsx` now records root `pointerdown`
in a flag cleared by a timer. The `focusin` handler skips selection restoration while
the flag is set, letting the browser handle pointer-driven focus.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
