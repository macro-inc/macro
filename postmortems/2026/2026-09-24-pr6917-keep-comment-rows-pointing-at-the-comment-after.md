---
pr: 6917
title: "fix(notifications): keep comment rows pointing at the comment after they are read"
date: 2026-09-24
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/inbox-view/components/HomeListEntity.tsx"
  - "apps/web/src/features/inbox-view/components/home-press.test.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/document-comment-notification.ts"
severity: user-facing
source: enriched
---

# fix(notifications): keep comment rows pointing at the comment after they are read

[#6917](https://github.com/macro-inc/macro/pull/6917), merged 2026-09-24.

## Symptom

Reading a document comment notification turned its row into a plain document and stopped opening at the comment.

## Root cause

The document row label and `getDocumentCommentTarget` only considered unread comment notifications.

## Fix

The row display and navigation pick the newest comment notification that is still outstanding, including read ones. Marking it done restores regular document behavior.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/utils.test.ts` checks read and done comment targets. The row rendering test covers the same distinction.

## Prior art

- [#6869](https://github.com/macro-inc/macro/pull/6869): Introduced the unread-only comment targeting behavior.
