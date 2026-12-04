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
source: backfilled
---

# fix(calendar): clear unread reminders when opening events

[#8528](https://github.com/macro-inc/macro/pull/8528), merged 2026-10-22.

## Symptom

_not recorded_

## Root cause

Opening a calendar reminder from Home could leave its unread dot visible while the read request completed. Direct calendar-grid selections did not mark reminders read.

## Fix

- Mark the clicked row's loaded notifications through the notification source, clearing the dot immediately and restoring it if the write fails.
- Mark direct grid selections by canonical event ID. Skip team projections and the navigation landing already handled by a list click.
- Cover pending responses, stale list snapshots, rollback, and retry; document the read behavior.

[Browser proof](https://gab-dev.tail90e751.ts.net/calendar-read-proof/): the dot clears while the GraphQL write is held. Screenshots use an anonymized event title; intercepted writes never reached the hosted backend.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications/tests/calendar-notification-read.test.ts`

## Prior art

_not recorded_
