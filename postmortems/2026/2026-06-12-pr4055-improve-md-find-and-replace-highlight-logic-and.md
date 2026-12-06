---
pr: 4055
title: "fix(md): improve md find and replace highlight logic and responsiveness"
date: 2026-06-12
area: "md"
crates: []
paths:
  - "js/app/packages/block-md/component/Block.tsx"
  - "js/app/packages/block-md/component/FindAndReplace.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/find-and-replace/findAndReplacePlugin.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/find-and-replace/searchHighlight.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/utils.ts"
  - "js/app/packages/core/hotkey/tokens.ts"
severity: user-facing
source: enriched
---

# fix(md): improve md find and replace highlight logic and responsiveness

[#4055](https://github.com/macro-inc/macro/pull/4055), merged 2026-06-12.

## Symptom

Find and Replace was disabled in the Markdown block.

## Root cause

In `block-md/component/Block.tsx`, the visibility condition always evaluated to false. The search update path also lacked a dirty-node check for content changes.

## Fix

Enable the control for ordinary Markdown and update `FindAndReplace.tsx` to scroll the current result into view. Refresh highlights only after content mutations in `MarkdownEditor.tsx` and skip publishing unchanged match offsets in `findAndReplacePlugin.ts`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
