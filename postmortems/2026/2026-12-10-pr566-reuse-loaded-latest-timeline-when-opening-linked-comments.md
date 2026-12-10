---
pr: 566
title: "fix(discussion): reuse loaded latest timeline when opening linked comments"
date: 2026-12-10
area: "discussion"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/lib/core/messages/EntityConversation.tsx"
  - "apps/web/src/lib/core/messages/comment-link.ts"
  - "apps/web/src/lib/core/messages/message-data.test.ts"
  - "apps/web/src/lib/queries/messages/document-messages.ts"
  - "apps/web/src/lib/queries/messages/tests/timeline.test.ts"
  - "apps/web/src/lib/queries/messages/timeline-entries.ts"
  - "postmortems/2026/2026-12-10-pr566-reuse-loaded-latest-timeline-when-opening-linked-comments.md"
severity: user-facing
source: written
---

# fix(discussion): reuse loaded latest timeline when opening linked comments

[#566](https://github.com/macro-inc/macro-internal/pull/566).

## Symptom

Opening a Markdown document from a comment notification or switching between comment notifications on the same document caused the Discussion section to collapse back to `"Loading conversation"` after its comments had already loaded, delaying landing on the linked comment and making an extra timeline request.

## Root cause

`DocumentDiscussion` keeps `targetId` as `null` until `useMessageRootsQuery` (`['messages', parent, null]`) and `useMessageLink` confirm the linked comment belongs to an unanchored root. While resolving, `EntityConversation` already observed `['messages', parent, null]`; once `discussionTarget` flipped from `null` to the comment ID, `EntityConversation` unconditionally passed `target.rootId` as `loadAroundMessageId` to `useMessageTimelineQuery`, switching to an uncached `['messages', parent, rootId]` query key that reset `isPending` to `true`, cleared rendered messages, and issued a redundant `/timeline?around=<rootId>` fetch even when `rootId` was already in the loaded latest timeline. `useMessageLink` also waited on `/items/<commentId>` even when the linked root or preview reply was already present in the loaded timeline.

## Fix

Added pure timeline helpers (`hasTimelineRoot`, `resolveMessageLinkInThreads`, `resolveTimelineMessageLink`, and `resolveUnanchoredDiscussionTarget`) in `timeline-entries.ts`, taught `useMessageLink` (`document-messages.ts`) to resolve roots and preview replies immediately from loaded threads or cached latest timeline pages while allowing fresh item lookups to override tombstoned replies, updated `DocumentDiscussion.tsx` to pass `roots.hasData ? roots.data : undefined`, and added `createConversationTimelineWindow` (`comment-link.ts`, wired into `EntityConversation.tsx`) so `loadAroundMessageId` stays `null` whenever `rootId` is already present in the latest timeline pages.

## How it was found

Reproduced in development on desktop (`1440x1000`) and phone (`390x844` touch) by opening comment notifications on short and long synthetic Markdown documents in the Notifications split preview while recording Chrome DevTools performance and network traces.

## Prevention

Extended `apps/web/src/lib/core/messages/message-data.test.ts` and `apps/web/src/lib/queries/messages/tests/timeline.test.ts` with unit tests covering timeline-first and item-first settlement orders, switching between stacked comment notifications without loading flashes or extra timeline fetches, `around: rootId` fallback when a linked root is absent from cached latest pages, anchored-comment filtering, and tombstoned preview-reply overrides.

## Prior art

- [#13599](https://github.com/macro-inc/macro/pull/13599) `postmortems/2026/2026-12-04-pr13599-open-comment-links-and-notifications-at-the-comment-on-a-phone.md`: `EntityDiscussion` treats `targetId={undefined}` as falling back to the URL `comment_id` (opening the phone Discussion sheet), so `DocumentDiscussion` passes `null` until a linked comment is confirmed unanchored.
- [#13475](https://github.com/macro-inc/macro/pull/13475): `followMessageLink` in `EntityDiscussion.tsx` tracks reader takeover from the URL `comment_id` immediately while waiting for `DocumentDiscussion` to resolve `targetId` and `scrollReady`.
- [#12762](https://github.com/macro-inc/macro/pull/12762) `postmortems/2026/2026-12-01-pr12762-land-on-a-linked-message-that-loads-after-the-wait.md`: `EntityDiscussion` starts `scrollToRenderedTarget` only once the linked message mounts after host layout readiness.
- [#8487](https://github.com/macro-inc/macro/pull/8487) `postmortems/2026/2026-10-21-pr8487-finish-first-click-discussion-navigation.md`: `DocumentDiscussion` gates `EntityDiscussion` scrolling on `state.editor.md.locationReady` so editor layout above Discussion settles before landing on a comment.
