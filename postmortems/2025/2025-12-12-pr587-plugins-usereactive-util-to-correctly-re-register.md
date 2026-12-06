---
pr: 587
title: "fix(md): plugins.useReactive util to correctly re-register plugins on reactive props"
date: 2025-12-12
area: "md"
crates: []
paths:
  - "js/app/packages/block-canvas/component/nodes/TextBox.tsx"
  - "js/app/packages/block-md/component/MarkdownEditor.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/core/MarkdownTextarea.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/pluginManager.ts"
severity: user-facing
source: enriched
---

# fix(md): plugins.useReactive util to correctly re-register plugins on reactive props

[#587](https://github.com/macro-inc/macro/pull/587), merged 2025-12-12.

## Symptom

_not recorded_

## Root cause

Lexical plugin registration in the canvas text box and shared markdown textarea read
changing props once. The markdown editor also called `plugins.use` inside a title-editor
effect without cleaning up the previous plugin on each rerun.

## Fix

`js/app/packages/core/component/LexicalMarkdown/plugins/pluginManager.ts` adds
`useReactive`, which cleans up the current registration before replacing it on a
dependency change and disposes the effect at teardown. `TextBox.tsx`,
`MarkdownEditor.tsx`, and `MarkdownTextarea.tsx` use it for root styles or keyboard
plugins tied to changing inputs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
