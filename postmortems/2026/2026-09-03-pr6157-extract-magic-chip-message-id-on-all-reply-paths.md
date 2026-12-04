---
pr: 6157
title: "fix(channel/agent): extract magic chip message + id on all reply paths"
date: 2026-09-03
area: "channel/agent"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/create-channel-hotkeys.ts"
  - "apps/web/src/features/channel/Channel/tests/create-channel-hotkeys.test.tsx"
  - "apps/web/src/features/channel/Message/SwipeToReplyRow.tsx"
  - "apps/web/src/features/channel/Message/browser-selection.ts"
  - "apps/web/src/features/channel/Thread/create-thread-hotkeys.ts"
  - "apps/web/src/features/channel/Thread/tests/message-actions.test.ts"
severity: user-facing
source: enriched
---

# fix(channel/agent): extract magic chip message + id on all reply paths

[#6157](https://github.com/macro-inc/macro/pull/6157), merged 2026-09-03.

## Symptom

A keyboard or swipe reply to a message with rendered decorator content could have an
empty reply preview.

## Root cause

The channel and thread hotkeys and swipe row passed only the message object, omitting
the rendered and selected text available to the hover reply action.

## Fix

`apps/web/src/features/channel/Message/browser-selection.ts` adds a mounted-message
lookup for the preview text. Channel and thread hotkeys and `SwipeToReplyRow.tsx`
include those fields when invoking reply.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Channel/tests/create-channel-hotkeys.test.tsx` checks
that Enter passes resolved text.
`apps/web/src/features/channel/Thread/tests/message-actions.test.ts` covers a
reply-target and magic chip that need a rendered preview.

## Prior art

None found.
