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
source: enriched
---

# fix(calendar): say who asked to join in the join request notification row

[#8637](https://github.com/macro-inc/macro/pull/8637), merged 2026-10-23.

## Symptom

Home displayed calendar join requests as plain event titles, so the recipient could not identify the request or requester.

## Root cause

The Home calendar row did not resolve a join-request notification for its title.

## Fix

Share the newest outstanding notification rule in `row-notification.ts` and use it for calendar joins and comments. Render the requester and person-plus icon in `HomeListEntity.tsx` when the join request qualifies.

## How it was found

_not recorded_

## Prevention

Update `apps/web/src/features/home/components/home-press.test.tsx` for notification-based calendar row titles.

## Prior art

None found.
