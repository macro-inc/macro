---
pr: 8528
title: "fix(calendar): clear unread reminders when opening events"
date: 2026-10-22
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/calendar/mark-event-notifications-seen.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/tests/calendar-notification-read.test.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): clear unread reminders when opening events

[#8528](https://github.com/macro-inc/macro/pull/8528), merged 2026-10-22.

## Symptom

Opening a calendar reminder from Home could leave an unread dot visible until the write finished. Clicking directly in the grid did not mark reminders read.

## Root cause

The row open path did not update the clicked row through the notification source, and direct grid selection had no corresponding write.

## Fix

Mark loaded row notifications through the source with rollback on failure. Mark direct grid selections by canonical event ID, skipping projections and already-handled navigation.

## How it was found

_not recorded_

## Prevention

Test pending writes, stale snapshots, rollback, and retries in `apps/web/src/features/notifications/tests/calendar-notification-read.test.ts`.

## Prior art

None found.
