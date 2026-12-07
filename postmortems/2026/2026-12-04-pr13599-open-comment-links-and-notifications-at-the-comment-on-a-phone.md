---
pr: 13599
title: "fix(discussion): open comment links and notifications at the comment on a phone"
date: 2026-12-04
area: "discussion"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/back-interceptor.test.ts"
  - "apps/web/src/components/app/split-layout/back-interceptor.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.test.ts"
  - "apps/web/src/components/discussion/mobile-discussion.test.tsx"
  - "apps/web/src/components/discussion/mobile-discussion.tsx"
  - "apps/web/src/features/block-md/comments/CommentThreadDrawer.tsx"
  - "apps/web/src/features/block-md/comments/MessageCommentsProvider.tsx"
  - "apps/web/src/features/block-md/comments/commentLayout.ts"
  - "apps/web/src/features/block-md/markdown-route.ts"
  - "apps/web/src/features/block-md/primitives/create-markdown-route-navigation.test.ts"
  - "apps/web/src/features/block-md/primitives/create-markdown-route-navigation.ts"
  - "apps/web/src/features/home/home-route.ts"
  - "apps/web/src/features/next-soup/search-navigation.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications-inbox/open-notification-in-split.ts"
  - "apps/web/src/features/notifications/notification-navigation.ts"
  - "apps/web/src/features/notifications/tests/crm-discussion-navigation.test.ts"
  - "apps/web/src/features/notifications/tests/spreadsheet-comment-navigation.test.ts"
  - "apps/web/src/lib/core/component/LexicalMarkdown/component/core/BlockLink.tsx"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.test.ts"
  - "apps/web/src/lib/core/messages/scroll-to-rendered-target.ts"
  - "apps/web/src/routes/routes.ts"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/notifications.md"
  - "postmortems/2026/2026-12-04-pr13599-open-comment-links-and-notifications-at-the-comment-on-a-phone.md"
severity: user-facing
source: written
---

# fix(discussion): open comment links and notifications at the comment on a phone

[#13599](https://github.com/macro-inc/macro/pull/13599), merged 2026-12-04.

## Symptom

On a phone, a comment notification, a comment link chip or a pasted comment link opened the task, document or project but not the comment: the Discussion sheet stayed closed and an anchored comment's thread did not open.

## Root cause

Several paths dropped the comment. Notifications rows went through the touch rule that opens a document row without its comment (#7328). A notification opened from a row's stack, and a link chip, sent the comment to the document's block handle after the open; a phone pane mounts the block twice while opening and the first mount's cleanup removes the handle, so `getBlockHandle` timed out. The `legacy-content` route a phone keeps a pasted `/app/task/<id>?comment_id=` link on did not keep document URL keys. Home's phone fallback passed the comment as block params, which the full document block ignores.

## Fix

The comment travels in the opened pane's route search (`markdown-detail` gains `commentId`), which `createMarkdownRouteNavigation` hands to whichever mount survives. `markdownCommentRoute` builds it for Home's fallback, Notifications rows and stack items (`commentOnTouch`, passed only by Notifications) and chips to another page. `legacy-content` keeps the document URL keys. An open Discussion sheet or comment thread claims Back, and Back claims became a stack. A linked comment taller than its view opens at its start, and an anchored highlight lands above the thread drawer.

## How it was found

A task in an app polish review, reproduced on dev at 390 px touch with real notifications between test accounts.

## Prevention

Unit tests that fail without the fix: the route search and its delivery, legacy deep links and the mention resolver, Notifications rows and stack items on touch, Home's fallback, the Back stack and the sheet's Back, and the tall-comment and drawer landings. The shared block-handle loss on a phone double mount is not fixed here; comments route around it.

## Prior art

- [#7328](https://github.com/macro-inc/macro/pull/7328) postmortems/2026/2026-10-20-pr7328-stop-a-document-row-from-opening-its-comment.md: on touch a document row opens without its comment on purpose; this fix keeps that for Home and Files and opts Notifications in.
- [#6884](https://github.com/macro-inc/macro/pull/6884) postmortems/2026/2026-09-23-pr6884-navigate-an-open-document-when-a-comment-mention.md: comment navigation into an open document depends on its registered block handle, the dependency a phone double mount breaks.
- [#7332](https://github.com/macro-inc/macro/pull/7332) postmortems/2026/2026-10-15-pr7332-route-android-system-back-through-the-active.md: system Back reaches views through `runSplitBack` and `useSplitBackInterceptor`, which the sheet and thread now claim.
