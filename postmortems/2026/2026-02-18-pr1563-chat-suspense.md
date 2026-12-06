---
pr: 1563
title: "fix: chat suspense"
date: 2026-02-18
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/app/component/rightbar/Rightbar.tsx"
  - "js/app/packages/block-chat/component/Chat.tsx"
  - "js/app/packages/core/component/AI/component/message/ChatMessages.tsx"
  - "js/app/packages/core/component/AI/context/ChatContext.tsx"
  - "js/app/packages/core/component/AI/signal/attachment.ts"
  - "js/app/packages/core/component/AI/signal/globalAttachments.tsx"
  - "js/app/packages/core/component/AI/signal/tabAttachments.ts"
  - "js/app/packages/core/component/AI/util/uploadToChat.ts"
severity: user-facing
source: enriched
---

# fix: chat suspense

[#1563](https://github.com/macro-inc/macro/pull/1563), merged 2026-02-18.

## Symptom

_not recorded_

## Root cause

The chat context read tab attachments through a hook inside each chat.

## Fix

Move shared attachment data into `js/app/packages/core/component/AI/signal/globalAttachments.tsx` and initialize it from `Root.tsx`. Make `ChatContext.tsx` observe the global tab attachments and source attachable history from the global state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
