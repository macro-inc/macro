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
source: backfilled
---

# fix(notifications): keep comment rows pointing at the comment after they are read

[#6917](https://github.com/macro-inc/macro/pull/6917), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

A document row for a comment notification stopped reading "Alice mentioned you on Plan" and stopped opening at the comment as soon as the notification was read, because #6869 only looked at unread comment notifications. The row now stands for its newest comment notification that isn't done, read or not, the way a channel thread row keeps pointing at its reply; marking the notification done is what turns it back into the plain document.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/inbox-view/components/home-press.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
