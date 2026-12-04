---
pr: 1375
title: "fix: preview rename non existent query"
date: 2026-02-06
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/block-canvas/component/nodes/EntityMention.tsx"
  - "js/app/packages/block-channel/component/AttachmentsModal.tsx"
  - "js/app/packages/block-channel/component/Message/MessageAttachments.tsx"
  - "js/app/packages/block-chat/component/TopBar.tsx"
  - "js/app/packages/core/component/AI/component/input/Attachment.tsx"
  - "js/app/packages/core/component/AI/component/message/UserMessage.tsx"
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/EntityIcon.tsx"
  - "js/app/packages/core/component/ItemPreview.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentCard.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/DocumentMention.tsx"
  - "js/app/packages/core/component/LexicalMarkdown/component/decorator/Snapshot.tsx"
  - "js/app/packages/core/component/NotificationRenderer.tsx"
  - "js/app/packages/core/component/Properties/hooks/usePropertyEntityDisplay.tsx"
  - "js/app/packages/core/component/RecipientSelector.tsx"
  - "js/app/packages/core/component/References.tsx"
  - "js/app/packages/core/internal/App.tsx"
  - "js/app/packages/macro-entity/src/queries/rename.ts"
  - "js/app/packages/queries/preview/index.ts"
  - "js/app/packages/queries/preview/preview.ts"
  - "js/app/packages/queries/preview/types.ts"
severity: user-facing
source: enriched
---

# fix: preview rename non existent query

[#1375](https://github.com/macro-inc/macro/pull/1375), merged 2026-02-06.

## Symptom

An entity preview could keep its old name after a rename.

## Root cause

The chat rename handlers in the right bar and chat top bar wrote names through
`setPreviewData`, which targeted a preview query that did not exist for the item.

## Fix

`js/app/packages/app/component/rightbar/Rightbar.tsx` and the chat top bar remove their
direct preview-cache writes. The right bar calls `useWaitChatRename` from
`js/app/packages/macro-entity/src/queries/rename.ts`, and preview callers pass the
entity ID and type through the updated preview interface.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
