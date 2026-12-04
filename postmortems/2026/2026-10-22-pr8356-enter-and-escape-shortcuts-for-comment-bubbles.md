---
pr: 8356
title: "fix(comments): Enter and Escape shortcuts for comment bubbles"
date: 2026-10-22
area: "comments"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ThreadReplyChannelInput.tsx"
  - "apps/web/src/lib/core/comments/Thread.tsx"
  - "apps/web/src/lib/core/comments/discussion/Discussion.tsx"
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.test.tsx"
  - "apps/web/src/lib/core/messages/MessageThread.tsx"
  - "docs/agent-guide/documents.md"
severity: user-facing
source: backfilled
---

# fix(comments): Enter and Escape shortcuts for comment bubbles

[#8356](https://github.com/macro-inc/macro/pull/8356), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Jude asked for the same keyboard shortcuts as chat when editing/replying to comments on docs. On a focused comment bubble, Enter did nothing — you had to click **Reply** to open the composer (chat opens reply on Enter). Escape also did not dismiss the bubble or reply composer consistently.

## Fix

Document comment bubbles are not channel-selected messages, so channel selection hotkeys never ran. When the margin card is active:

1. The thread takes keyboard focus (`tabindex=-1`) so the hotkey DOM scope is live.
2. **Enter** opens a reply (same as the Reply action); Enter inside the composer still sends.
3. **Escape** exits the reply composer first (`onEscape` on the reply `ChannelInput`), then closes the card.

```
bubble focused → Enter → reply composer focused
reply focused  → Enter → send
reply focused  → Esc   → close composer, bubble stays
bubble focused → Esc   → close bubble
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/messages/MessageThread.test.tsx`

## Prior art

_not recorded_
