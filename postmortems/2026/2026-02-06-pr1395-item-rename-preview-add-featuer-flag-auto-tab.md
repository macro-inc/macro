---
pr: 1395
title: "fix: item rename preview + add featuer flag auto tab attachments"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/AI/component/input/useChatInput.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/constant/featureFlags.ts"
  - "js/app/packages/macro-entity/src/queries/rename.ts"
severity: user-facing
source: enriched
---

# fix: item rename preview + add featuer flag auto tab attachments

[#1395](https://github.com/macro-inc/macro/pull/1395), merged 2026-02-06.

## Symptom

AI attachment labels could retain an old item name after a rename.

## Root cause

`ChatAttachment` in `Attachment.tsx` took the label from captured metadata for documents, channels, and projects.

## Fix

Read live names through `useItemPreviewData` for supported items in `Attachment.tsx` while preserving the snapshot representation. Update the rename cache helpers in `rename.ts` and gate automatic tab attachments in `useChatInput.tsx` with `ENABLE_AI_AUTO_TAB_ATTACHMENTS`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1375](https://github.com/macro-inc/macro/pull/1375): addressed the item preview query used during rename.
