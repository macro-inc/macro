---
pr: 8637
title: "fix(calendar): say who asked to join in the join request notification row"
date: 2026-10-23
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/home/components/HomeListEntity.tsx"
  - "apps/web/src/features/home/components/home-press.test.tsx"
  - "apps/web/src/features/notifications/document-comment-notification.ts"
  - "apps/web/src/features/notifications/row-notification.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: backfilled
---

# fix(calendar): say who asked to join in the join request notification row

[#8637](https://github.com/macro-inc/macro/pull/8637), merged 2026-10-23.

## Symptom

_not recorded_

## Root cause

Home listed a request to join a calendar event under the event's title alone, with a calendar glyph, so the sharer could not tell it was a request or who made it. Comment rows already read `<sender> commented on <document>`, and the phone's Home cards already say `<requester> asked to join`.

## Fix

- A calendar event row whose newest outstanding notification is a join request reads `<requester> asked to join <event>` with a person-plus glyph, like a comment row. A reminder or a done request leaves the plain title, and Home's cutoff still stops newer own activity from borrowing an older request's label.
- `notifications/row-notification.ts` holds the newest-outstanding-notification rule both row kinds use; `getDocumentCommentNotification` now calls it and behaves as before.
- The row title component is shared and renamed from `HomeCommentTitle` to `HomeNotificationTitle`.
- The calendar agent guide and `apps/web/AGENTS.md` describe the label.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/home/components/home-press.test.tsx`

## Prior art

_not recorded_
