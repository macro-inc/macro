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
source: backfilled
---

# fix(md): fix selection after programmatic block node delete

[#4284](https://github.com/macro-inc/macro/pull/4284), merged 2026-06-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- **fix: keep caret aligned after deleting code blocks**
- **fix(md): fix selection after programmit block node delete**

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `js/app/packages/core/component/LexicalMarkdown/plugins/code/deleteCodeNode.test.ts`
- `js/app/packages/core/component/LexicalMarkdown/plugins/shared/removeNodeAndRestoreSelection.test.ts`

## Prior art

_not recorded_
