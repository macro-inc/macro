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
source: backfilled
---

# fix: preview rename non existent query

[#1375](https://github.com/macro-inc/macro/pull/1375), merged 2026-02-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

ensures that renaming correctly works with previews. cleans up a bunch of stuff around previews as well

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
