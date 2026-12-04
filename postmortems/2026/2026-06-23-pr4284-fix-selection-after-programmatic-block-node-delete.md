---
pr: 4284
title: "fix(md): fix selection after programmatic block node delete"
date: 2026-06-23
area: "md"
crates: []
paths:
  - "js/app/packages/core/component/LexicalMarkdown/component/accessory/CodeBoxAccessory.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/HorizontalRule.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownImage.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/MarkdownVideo.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/code/deleteCodeNode.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/code/deleteCodeNode.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/removeNodeAndRestoreSelection.test.ts"
  - "js/app/packages/core/component/LexicalMarkdown/plugins/shared/removeNodeAndRestoreSelection.ts"
severity: user-facing
source: enriched
---

# fix(md): fix selection after programmatic block node delete

[#4284](https://github.com/macro-inc/macro/pull/4284), merged 2026-06-23.

## Symptom

Deleting a code block or another embedded markdown block through its UI could leave the caret out of position.

## Root cause

The decorator and accessory handlers removed nodes directly without reanchoring selection.

## Fix

Add `removeNodeAndRestoreSelection` and use it in the embedded block delete handlers. Route code box deletion through `deleteCodeNode.ts` so the shared helper can put the caret on a surviving node boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
