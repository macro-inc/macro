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
source: enriched
---

# fix(calendar): turn off Google calendars that can no longer sync

[#11328](https://github.com/macro-inc/macro/pull/11328), merged 2026-11-18.

## Symptom

Google calendars with older grants could stop syncing while stale events still appeared as current and the account showed ready.

## Root cause

The Google poller, push scheduler, and backfill skipped links that lacked both current calendar scopes, leaving older broad-scope accounts marked ready.

## Fix

The calendar scheduler disables accounts whose stored grants no longer meet calendar capability, rechecking the link before updating. `SetupStatus.tsx` and `CalendarPermissionPrompt.tsx` show reconnect guidance.

## How it was found

_not recorded_

## Prevention

`crates/calendar_events/src/outbound/pg/test.rs` and `services/calendar_service/src/calendar_outbox/test.rs` cover the backend path. Calendar setup and consent tests cover the reconnect state.

## Prior art

None found.
