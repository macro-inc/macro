---
pr: 6787
title: "fix(messages): offer people in every document composer's mention menu"
date: 2026-09-22
area: "messages"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/comments/CommentThreadDrawer.tsx"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/InlineMessageEditor.tsx"
  - "apps/web/src/features/channel/Channel/UnifiedEditInput.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/channel/Message/ChannelMessage.tsx"
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "apps/web/src/features/channel/Thread/ThreadReplyList.tsx"
  - "apps/web/src/features/channel/Thread/types.ts"
  - "apps/web/src/features/channel/use-message-participants.ts"
  - "apps/web/src/lib/core/comments/Thread.test.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/queries/contacts/contacts.ts"
severity: user-facing
source: enriched
---

# fix(messages): offer people in every document composer's mention menu

[#6787](https://github.com/macro-inc/macro/pull/6787), merged 2026-09-22.

## Symptom

The People section was missing from mentions in a document comment reply.

## Root cause

`ChannelInput` received participants from its caller. Thread replies tried to look up a channel ID unavailable on documents, and document edits lacked a participant prop.

## Fix

`ChannelInput.tsx` uses `useMessageParticipants` as its fallback. Channel composers get channel participants, and document composers get workspace contacts through the same shared input.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
