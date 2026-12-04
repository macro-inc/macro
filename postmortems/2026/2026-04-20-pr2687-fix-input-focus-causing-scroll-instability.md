---
pr: 2687
title: "fix(channels/lexical): fix input focus causing scroll instability"
date: 2026-04-20
area: "channels/lexical"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/builder/MarkdownShell.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/utils.ts"
severity: user-facing
source: enriched
---

# fix(channels/lexical): fix input focus causing scroll instability

[#2687](https://github.com/macro-inc/macro/pull/2687), merged 2026-04-20.

## Symptom

Autofocusing a Markdown editor could cause the surrounding view to scroll unexpectedly.

## Root cause

`MarkdownShell.tsx` invoked `editor.focus()` without suppressing Lexical's scroll-into-view behavior.

## Fix

The shell calls `focusEditorWithoutScroll` from `LexicalMarkdown/utils.ts`. The helper wraps the focus in an editor update with `SKIP_SCROLL_INTO_VIEW_TAG`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
