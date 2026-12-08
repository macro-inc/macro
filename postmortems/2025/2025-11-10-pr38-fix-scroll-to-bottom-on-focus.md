---
pr: 38
title: "fix(md): fix scroll to bottom on focus"
date: 2025-11-10
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
severity: user-facing
source: enriched
---

# fix(md): fix scroll to bottom on focus

[#38](https://github.com/macro-inc/macro/pull/38), merged 2025-11-10.

## Symptom

Focusing the Markdown editor scrolled to the bottom of the document.

## Root cause

The `focusin` listener in `MarkdownEditor.tsx` called `editor.focus()` without specifying a default selection.

## Fix

The listener now passes `defaultSelection: 'rootStart'` to `editor.focus`. When focus needs a default selection, it starts at the document root's beginning.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
