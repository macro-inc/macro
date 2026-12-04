---
pr: 6628
title: "fix(comments): simplify document discussion controls"
date: 2026-09-21
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MessageDocumentDiscussion.test.tsx"
  - "apps/web/src/features/channel/Input/ChannelInput.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.test.tsx"
  - "apps/web/src/lib/core/messages/DocumentConversation.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.test.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
  - "apps/web/src/lib/queries/messages/keys.ts"
  - "apps/web/src/lib/queries/messages/references.ts"
  - "apps/web/src/lib/queries/messages/tests/references.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/messages.ts"
  - "docs/AGENT_GUIDE/documents.md"
severity: user-facing
source: enriched
---

# fix(comments): simplify document discussion controls

[#6628](https://github.com/macro-inc/macro/pull/6628), merged 2026-09-21.

## Symptom

The document discussion header took up space above the first message, and the margin composer drew another surface inside its parent card.

## Root cause

`MessageThread` rendered resolve and delete actions in a dedicated header. The margin thread used the default standalone chrome from `ChannelInput`.

## Fix

The document discussion drops the separate header and its management props. `Thread.tsx` passes the margin composer layout through to `ChannelInput` so the parent card supplies the framing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
