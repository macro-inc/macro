---
pr: 11328
title: "fix(calendar): turn off Google calendars that can no longer sync"
date: 2026-11-18
area: "calendar"
crates:
  - "calendar_events"
  - "calendar_service"
  - "web"
paths:
  - ".sqlx/query-9d15e41b36d0c45d57353500c43ebc8aad25d92a47bb17ffed26a4c7c2b44b4c.json"
  - ".sqlx/query-c2d1356e680c76739b5bdd7352d28b541ddfe432987aaad87c84cffa65a1feaf.json"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.test.tsx"
  - "apps/web/src/features/auth/CalendarPermissionPrompt.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.test.tsx"
  - "apps/web/src/features/calendar-view/components/SetupStatus.tsx"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts"
  - "apps/web/src/features/calendar/hooks/use-calendar-accounts.ts"
  - "apps/web/src/lib/core/email-link/consent.test.ts"
  - "apps/web/src/lib/core/email-link/consent.ts"
  - "apps/web/src/lib/i18n/locales/en.ts"
  - "apps/web/src/lib/i18n/locales/en/calendar-prompt.ts"
  - "crates/calendar_events/AGENTS.md"
  - "crates/calendar_events/src/domain/ports.rs"
  - "crates/calendar_events/src/domain/service.rs"
  - "crates/calendar_events/src/outbound/pg.rs"
  - "crates/calendar_events/src/outbound/pg/test.rs"
  - "docs/agent-guide/calendar.md"
  - "services/calendar_service/src/calendar_outbox.rs"
  - "services/calendar_service/src/calendar_outbox/test.rs"
severity: user-facing
source: backfilled
---

# fix(calendar): turn off Google calendars that can no longer sync

[#11328](https://github.com/macro-inc/macro/pull/11328), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

In August 2026 Macro narrowed the Google scopes it requests, from the broad `calendar` scope to `calendar.events` plus `calendar.calendarlist.readonly`. Since then, a grant counts as calendar capability only with both narrow scopes (`GOOGLE_CALENDAR_SCOPES`). The broad scope deliberately never counts (`GOOGLE_CALENDAR_FULL_SCOPE`, `has_calendar_capability`).

Inboxes connected before the narrowing still report only the broad scope, so the Google poller, the push scheduler and the backfill claim have skipped them ever since. Their accounts kept `sync_status = 'ready'` with no error. Their months-old events kept showing as current in every reader:
- occurrences (REST, GraphQL, agent tools);
- previews, ICS export and the change feed;
- Soup and the feeds, search, reminders;
- booking availability.

Settings asked for calendar permission, but nothing on the calendar said it had stopped.

## Fix

```
hourly scheduler round (and the first round after startup)
  └─ Google accounts not disabled whose stored grant lacks the capability (at most 10)
       └─ per account, in its own transaction:
            lock the email link (FOR UPDATE SKIP LOCKED)
            re-check the grant
            disable_calendar_capability_tx
              account disabled, calendars deleted, sources and events removed
re-grant ─► apply_google_grant: account back to pending, full re-import
```

This is the existing treatment for a grant without the capability, applied to the accounts that never went through it:
- `apply_google_grant` runs the same `disable_calendar_capability_tx` when a grant loses calendar;
- Outlook's claim maintenance runs it for an Outlook account whose grant lacks `Calendars.ReadWrite`.

It removes the stale copy from every reader at once, with no per-reader predicates.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/auth/CalendarPermissionPrompt.test.tsx`
- `apps/web/src/features/calendar-view/components/SetupStatus.test.tsx`
- `apps/web/src/features/calendar/hooks/use-calendar-accounts.test.ts`
- `apps/web/src/lib/core/email-link/consent.test.ts`

## Prior art

_not recorded_
